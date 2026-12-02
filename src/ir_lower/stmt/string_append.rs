//! Purpose:
//! Lowers same-local string accumulation with an explicit destination-owner transfer.
//!
//! Called from:
//! - `local_assignments::lower_assign` before ordinary retaining assignment lowering.
//!
//! Key details:
//! - `$s .= e` and `$s = $s . e1 . e2 ...` append each segment to the local's own buffer, which
//!   grows geometrically, instead of copying the whole accumulated string on every statement.
//! - A segment that may store into the destination (an assignment, an increment, a by-reference
//!   argument, a by-reference closure capture) keeps ordinary concat lowering.
//! - Every segment is evaluated, left to right, before the first append, so a throwing segment
//!   leaves the destination untouched, exactly as PHP's concat chain does. PHP reads the
//!   destination when its concat executes; no segment can write it, so the read time is moot.
//! - A borrowed segment is copied when a later segment can run user code, which could release
//!   the borrowed storage before the append reads it.

use super::*;
use crate::ir_lower::expr::{
    coerce_to_string_at_span, lower_with_pending_owners, persist_pending_string,
    release_binary_operand_temporary, unpin_in_flight_owners,
};
use crate::parser::ast::BinOp;

/// Consumes one local owner for a proved append chain whose segments cannot write the local.
pub(super) fn try_lower(
    ctx: &mut LoweringContext<'_, '_>, name: &str, value: &Expr, span: Span,
) -> bool {
    let Some(segments) = append_segments(value, name) else { return false; };
    let Some(slot) = ctx.consuming_string_slot(name, span) else { return false; };
    match segments.as_slice() {
        [segment] if matches!(&segment.kind, ExprKind::Variable(source) if source == name) => {
            if !rhs_is_plain_string(ctx, name) { return false; }
        }
        // A segment reading the destination may borrow its buffer, which an earlier append
        // of the chain reallocates before the later append reads it.
        _ if segments.iter().any(|segment| segment_mentions_local(segment, name)) => return false,
        _ => {}
    }
    if segments.iter().any(|segment| segment_writes_local(segment, name)) { return false; }

    let mut values: Vec<LoweredValue> = Vec::with_capacity(segments.len());
    for (index, segment) in segments.iter().enumerate() {
        let lowered = if values.is_empty() {
            lower_segment(ctx, segment)
        } else {
            let (lowered, pins) = lower_with_pending_owners(ctx, &mut values, segment.span, |ctx| {
                lower_segment(ctx, segment)
            });
            unpin_in_flight_owners(ctx, pins, segment.span);
            lowered
        };
        let later_runs_code = segments[index + 1..]
            .iter()
            .any(|later| !crate::ir_lower::expr::is_inert_operand(later));
        let lowered = if later_runs_code && segment_is_borrowed(ctx, lowered) {
            persist_pending_string(ctx, lowered, segment.span)
        } else {
            lowered
        };
        values.push(lowered);
    }
    for (segment, rhs) in segments.iter().zip(values) {
        let lhs = ctx.load_local(name, Some(span));
        let result = ctx.emit_owned_value(Op::StrAppend, vec![lhs.value, rhs.value],
            Some(Immediate::LocalSlot(slot)), PhpType::Str, Op::StrAppend.default_effects(), Some(span));
        ctx.store_consumed_string(name, slot, result, span);
        release_binary_operand_temporary(ctx, rhs, segment.span);
    }
    true
}

/// Splits `$name . e1 . e2 ...` (the parser's left-nested concat spine) into `[e1, e2, ...]`.
fn append_segments<'a>(value: &'a Expr, name: &str) -> Option<Vec<&'a Expr>> {
    let mut segments = Vec::new();
    let mut current = value;
    loop {
        let ExprKind::BinaryOp { op: BinOp::Concat, left, right } = &current.kind else {
            return None;
        };
        segments.push(right.as_ref());
        if matches!(&left.kind, ExprKind::Variable(source) if source == name) {
            break;
        }
        current = left;
    }
    segments.reverse();
    Some(segments)
}

/// Returns whether evaluating a segment may store into the destination local.
fn segment_writes_local(segment: &Expr, name: &str) -> bool {
    !matches!(&segment.kind, ExprKind::Variable(_))
        && crate::ir_lower::expr::expr_writes_local(segment, name)
}

/// Returns whether a segment names the destination, directly or as a closure capture.
fn segment_mentions_local(segment: &Expr, name: &str) -> bool {
    let mut found = false;
    crate::int_range::scan::walk_expr(segment, false, &mut |node| {
        if let crate::int_range::scan::Node::Expr(expr) = node {
            match &expr.kind {
                ExprKind::Variable(source) if source == name => found = true,
                ExprKind::Closure { captures, capture_refs, is_arrow, .. } => {
                    found |= *is_arrow || captures.iter().chain(capture_refs).any(|c| c == name);
                }
                _ => {}
            }
        }
    });
    found
}

/// Lowers one segment to string storage.
fn lower_segment(ctx: &mut LoweringContext<'_, '_>, segment: &Expr) -> LoweredValue {
    let value = lower_expr(ctx, segment);
    coerce_to_string_at_span(ctx, value, Some(segment.span))
}

/// Returns whether a segment string is a borrowed view rather than an owner or a literal.
fn segment_is_borrowed(ctx: &LoweringContext<'_, '_>, value: LoweredValue) -> bool {
    value.ir_type == IrType::Str
        && ctx.builder.value_ownership(value.value) != Ownership::Owned
        && ctx.builder.value_defining_op(value.value) != Some(Op::ConstStr)
}

/// Allows borrowed string parameters on RHS without transferring their ownership.
fn rhs_is_plain_string(ctx: &LoweringContext<'_, '_>, name: &str) -> bool {
    let Some(&slot) = ctx.local_slots.get(name) else { return false; };
    let Some(local) = ctx.builder.function().locals.get(slot.as_raw() as usize) else { return false; };
    local.kind == LocalKind::PhpLocal && local.ir_type == IrType::Str && local.php_type == PhpType::Str
        && ctx.local_type(name) == PhpType::Str && ctx.slot_is_initialized(slot)
        && !ctx.is_ref_bound_local(name) && !ctx.local_uses_global_storage(name)
        && !ctx.extern_globals.contains_key(name)
}
