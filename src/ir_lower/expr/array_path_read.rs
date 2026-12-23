//! Purpose:
//! Lowers `$a[k1][k2]...` over a boxed array as one quiet walk that boxes only the last element,
//! with the ordinary step-by-step reads behind it.
//!
//! Called from:
//! - `crate::ir_lower::expr::array_access::lower_array_access_with_missing_warning()`.
//!
//! Key details:
//! - Only literal keys and `int` locals qualify: evaluating them runs no code and warns about
//!   nothing, so the walk cannot reorder a diagnostic, and the ordinary reads may evaluate them
//!   again.
//! - The walk answers only full hits on arrays. Misses, nulls, strings, objects and reference
//!   markers return null and take the ordinary reads, which own every warning and handler.

use super::array_access::{array_access_result_type, lower_array_access_from_receiver};
use super::merge_temps::branch_to;
use super::*;

/// The most keys one walk takes; longer chains keep the ordinary reads.
const MAX_PATH_KEYS: usize = 8;

/// One subscript of a chain: its key and the `ArrayAccess` expression it belongs to.
type Step<'a> = (&'a Expr, &'a Expr);

/// Lowers `array[index]` (the expression `expr`) as a path read when it closes a chain of at
/// least two subscripts with effect-free keys, rooted in a variable. Returns `None`, having
/// emitted nothing, when the chain does not qualify.
pub(super) fn lower_array_path_read<'a>(
    ctx: &mut LoweringContext<'_, '_>,
    array: &'a Expr,
    index: &'a Expr,
    expr: &'a Expr,
) -> Option<LoweredValue> {
    let mut steps: Vec<Step<'a>> = vec![(index, expr)];
    let mut root = array;
    while let ExprKind::ArrayAccess { array, index } = &root.kind {
        steps.push((index, root));
        root = array;
    }
    steps.reverse();
    if steps.len() < 2 || steps.len() > MAX_PATH_KEYS {
        return None;
    }
    match &root.kind {
        ExprKind::Variable(name) if name != "GLOBALS" => {}
        _ => return None,
    }
    if !steps.iter().all(|(key, _)| key_is_effect_free(ctx, key)) {
        return None;
    }
    let receiver = lower_expr(ctx, root);
    if !walks_from(ctx, receiver, expr) {
        return Some(lower_steps(ctx, receiver, &steps));
    }
    let mut operands = vec![receiver.value];
    for (key, _) in &steps {
        operands.push(lower_expr(ctx, key).value);
    }
    let found = ctx.emit_value(
        Op::MixedPathGet,
        operands,
        None,
        PhpType::Mixed,
        Op::MixedPathGet.default_effects(),
        Some(expr.span),
    );
    ctx.builder.set_value_ownership(found.value, Ownership::Owned);
    let hit = ctx.emit_value(
        Op::MixedPathHit,
        vec![found.value],
        None,
        PhpType::Bool,
        Op::MixedPathHit.default_effects(),
        Some(expr.span),
    );
    let result = ctx.declare_owned_hidden_temp(PhpType::Mixed);
    let walked = ctx.builder.create_named_block("path.read.walked", Vec::new());
    let stepped = ctx.builder.create_named_block("path.read.steps", Vec::new());
    let merge = ctx.builder.create_named_block("path.read.merge", Vec::new());
    let initial = ctx.initialized_slots_snapshot();
    ctx.builder.terminate(Terminator::CondBr {
        cond: hit.value,
        then_target: walked,
        then_args: Vec::new(),
        else_target: stepped,
        else_args: Vec::new(),
    });

    ctx.builder.position_at_end(walked);
    crate::ir_lower::ownership::release_if_owned(ctx, receiver, Some(expr.span));
    store_value_into_temp(ctx, &result, PhpType::Mixed, found, expr.span);
    branch_to(ctx, merge);
    let walked_slots = ctx.initialized_slots_snapshot();

    ctx.builder.position_at_end(stepped);
    ctx.restore_initialized_slots(initial.clone());
    let value = lower_steps(ctx, receiver, &steps);
    store_value_into_temp(ctx, &result, PhpType::Mixed, value, expr.span);
    branch_to(ctx, merge);
    let stepped_slots = ctx.initialized_slots_snapshot();

    ctx.builder.position_at_end(merge);
    ctx.restore_initialized_slots(merge_initialized_slots_for_expr(
        &initial,
        walked_slots,
        true,
        stepped_slots,
        true,
    ));
    Some(take_owned_temp(ctx, &result, expr.span))
}

/// Whether evaluating a key runs no code and raises nothing.
fn key_is_effect_free(ctx: &LoweringContext<'_, '_>, key: &Expr) -> bool {
    match &key.kind {
        ExprKind::IntLiteral(_) | ExprKind::StringLiteral(_) => true,
        ExprKind::Variable(name) => ctx.local_type(name) == PhpType::Int,
        _ => false,
    }
}

/// Whether the evaluated root is a boxed value whose every subscript reads boxed again.
fn walks_from(ctx: &LoweringContext<'_, '_>, receiver: LoweredValue, expr: &Expr) -> bool {
    matches!(receiver.ir_type, IrType::Heap(IrHeapKind::Mixed))
        && ctx.builder.value_php_type(receiver.value).codegen_repr() == PhpType::Mixed
        && array_access_result_type(ctx, receiver.value, Op::RuntimeCall, expr) == PhpType::Mixed
}

/// Reads the chain one subscript at a time from an already evaluated root.
fn lower_steps(
    ctx: &mut LoweringContext<'_, '_>,
    receiver: LoweredValue,
    steps: &[Step<'_>],
) -> LoweredValue {
    steps.iter().fold(receiver, |receiver, (key, expr)| {
        lower_array_access_from_receiver(ctx, receiver, key, expr, true)
    })
}
