//! Purpose:
//! Lowers a two-dimensional element write into a typed list of lists (`$b[$i][$j] = v`,
//! `$b[$i][$j] -= v`) without converting the root to boxed `array<mixed>` storage.
//!
//! Called from:
//! - `crate::ir_lower::stmt::nested_array_writes::lower_nested_array_assign`.
//!
//! Key details:
//! - Only sites `crate::int_range::is_proven_nested_dim_write` proves are taken: both keys always
//!   name an element that already exists, the keys are literals or plain locals and the value
//!   writes nothing. Such a write can neither autovivify a row, nor append, nor promote a row
//!   to a hash, so the packed `array<array<T>>` layout stays exact. The proof also requires
//!   every other use of the root in the body to be safe on typed storage
//!   (`crate::int_range::list_roots`), so keeping the root typed changes no other read.
//! - The root must be a plain frame local whose current storage AND frame slot type are exactly
//!   `array<array<T>>` with a one-word scalar `T` (`int`/`float`), and the computed value must
//!   already be that `T`. A
//!   value of any other type is stored through the ordinary write-context path instead.
//! - The write is `ArrayGetForWrite` (copy-on-write separation of the root and of the row,
//!   each published back into the slot it came from) followed by an in-place `ArraySet` on the
//!   now-unique row, so a copy taken before the write (`$c = $b;`) keeps its old values.

use super::*;
use super::array_write_core::{desugared_element_update, ElementUpdate};

/// Lowers a proven two-dimensional list write. Returns `false`, having emitted nothing, when
/// the site does not qualify, so the caller takes the ordinary nested-write path.
pub(super) fn lower(
    ctx: &mut LoweringContext<'_, '_>,
    target: &Expr,
    value: &Expr,
    span: Span,
) -> bool {
    let Some((name, row, column, element)) = typed_list_target(ctx, target, span) else {
        return false;
    };
    if !matches!(
        desugared_element_update(value, span, |read| read == target),
        None | Some(ElementUpdate::Compound)
    ) {
        return false;
    }
    // The proof guarantees the value writes nothing and the keys are literals or plain locals,
    // so computing the value first (a compound update reads the existing element inside it)
    // observes the same keys the store then uses, exactly as PHP's delayed dimension fetch does.
    let lowered = lower_expr(ctx, value);
    if ctx.builder.insertion_block_is_terminated() {
        return true;
    }
    // Exact types: `codegen_repr` folds a resource into `int`, which must not count as one.
    let matches_element = ctx.builder.value_php_type(lowered.value) == element
        && lowered.ir_type == element_ir_type(&element);
    if !matches_element {
        // The element exists, so storing the computed value is the whole compound update too.
        super::nested_plain_writes::lower_store_of_lowered_value(ctx, target, lowered, span);
        return true;
    }
    let root_ty = ctx.local_type(&name);
    let PhpType::Array(row_ty) = root_ty else {
        unreachable!("typed_list_target checked the root storage");
    };
    let root = ctx.load_local(&name, Some(span));
    let row_key = lower_expr(ctx, row);
    let row_key = coerce_array_key_to_int_at_span(ctx, row_key, Some(row.span), true);
    let row_value = ctx.emit_value(
        Op::ArrayGetForWrite,
        vec![root.value, row_key.value],
        None,
        *row_ty,
        Op::ArrayGetForWrite.default_effects(),
        Some(span),
    );
    // The separated row belongs to the root's slot, not to this statement.
    ctx.builder.set_value_ownership(row_value.value, Ownership::Borrowed);
    let column_key = lower_expr(ctx, column);
    let column_key = coerce_array_key_to_int_at_span(ctx, column_key, Some(column.span), true);
    ctx.emit_void(
        Op::ArraySet,
        vec![row_value.value, column_key.value, lowered.value],
        None,
        Op::ArraySet.default_effects(),
        Some(span),
    );
    true
}

/// Returns `(root, row key, column key, element type)` for a proven write into a typed list of
/// one-word scalar lists held by a plain frame local.
fn typed_list_target<'e>(
    ctx: &LoweringContext<'_, '_>,
    target: &'e Expr,
    span: Span,
) -> Option<(String, &'e Expr, &'e Expr, PhpType)> {
    if !crate::int_range::is_proven_nested_dim_write(span) {
        return None;
    }
    let ExprKind::ArrayAccess { array, index: column } = &target.kind else { return None };
    let ExprKind::ArrayAccess { array: root, index: row } = &array.kind else { return None };
    let ExprKind::Variable(name) = &root.kind else { return None };
    let simple_key = |key: &Expr| match &key.kind {
        ExprKind::IntLiteral(_) => true,
        ExprKind::Variable(key) => ctx.local_type(key) == PhpType::Int,
        _ => false,
    };
    if !ctx.local_is_plain_frame_slot(name) || !simple_key(row) || !simple_key(column) {
        return None;
    }
    let storage = ctx.local_type(name);
    if ctx.local_mutation_type(name) != storage {
        return None;
    }
    // The fetch-for-write reloads its receiver from the frame slot as a raw array pointer, so
    // the slot itself must hold that typed array, not a boxed Mixed cell (an untyped, `mixed`
    // or nullable parameter, or a local whose slot another binding widened).
    let slot = ctx.plain_frame_local_slot(name)?;
    if ctx.builder.local_php_type(slot) != storage {
        return None;
    }
    // Exact element types: `codegen_repr` would also admit a resource row as `int`.
    let PhpType::Array(row_ty) = &storage else { return None };
    let PhpType::Array(element) = row_ty.as_ref() else { return None };
    matches!(element.as_ref(), PhpType::Int | PhpType::Float)
        .then(|| (name.clone(), &**row, &**column, (**element).clone()))
}

/// Returns the EIR register type a one-word scalar element is stored as.
fn element_ir_type(element: &PhpType) -> IrType {
    match element {
        PhpType::Float => IrType::F64,
        _ => IrType::I64,
    }
}
