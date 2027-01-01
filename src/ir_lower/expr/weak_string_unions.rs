//! Purpose:
//! Normalizes weak Stringable objects at registry-owned string-union argument boundaries.
//!
//! Called from:
//! - Builtin argument preparation after shared named and spread planning.
//!
//! Key details:
//! - The source argument is evaluated once, copied into a scoped PHP local, and rooted.
//! - Ordinary EIR string casts own conversion results and preserve callback exceptions.
//! - An array alternative is joined by the native `implode()` renderers, which call `__toString()`
//!   on boxed elements only: an array of bare objects is handed over with boxed elements.
//! - Strict callers and non-Stringable alternatives retain their existing validation path.

use super::*;
use super::compat_preludes::implode_elements_need_prelude;

/// Converts only weak Stringable objects while keeping other accepted union members unchanged.
pub(super) fn lower_weak_string_union_operand(
    ctx: &mut LoweringContext<'_, '_>, args: &[Expr], mut operands: Vec<ValueId>, arg: usize,
) -> Vec<ValueId> {
    if crate::source::current_strict_types() { return operands; }
    let Some(&operand) = operands.get(arg) else { return operands; };
    let ty = ctx.builder.value_php_type(operand);
    let span = args.get(arg).or_else(|| args.first()).map(|arg| arg.span).unwrap_or_else(Span::dummy);
    if let Some(boxed) = box_unrendered_elements(ctx, operand, &ty, span) {
        operands[arg] = boxed;
        return operands;
    }
    if !matches!(ty.codegen_repr(), PhpType::Object(_) | PhpType::Mixed | PhpType::Union(_)) {
        return operands;
    }
    let ir_type = ctx.builder.value_type(operand);
    let source = root_evaluated_call_argument(ctx,
        LoweredValue { value: operand, ir_type }, span);
    let borrowed = ctx.emit_value(Op::Borrow, vec![source.value], None, ty.clone(),
        Op::Borrow.default_effects(), Some(span));
    // Mixed string casts track the detached callback result as an owning temporary.
    let borrowed = if matches!(ty.codegen_repr(), PhpType::Mixed | PhpType::Union(_)) {
        borrowed
    } else {
        ctx.box_value_as_mixed(borrowed, PhpType::Mixed, Some(span))
    };
    let ty = PhpType::Mixed;
    let copied = crate::ir_lower::ownership::copy_assignment_value(ctx, borrowed, Some(span));
    let name = ctx.declare_synthetic_php_local(ty.clone());
    store_value_into_temp(ctx, &name, ty, copied, span);
    publish_scoped_value_local(ctx, &name, span);
    let variable = Expr::new(ExprKind::Variable(name), span);
    let condition = Expr::new(ExprKind::InstanceOf {
        value: Box::new(variable.clone()),
        target: InstanceOfTarget::Name(Name::unqualified("Stringable")),
    }, span);
    let converted = Expr::new(ExprKind::Cast {
        target: CastType::String, expr: Box::new(variable.clone()),
    }, span);
    let normalized = lower_expr(ctx, &Expr::new(ExprKind::Ternary {
        condition: Box::new(condition), then_expr: Box::new(converted), else_expr: Box::new(variable),
    }, span));
    operands[arg] = root_evaluated_call_argument(ctx, normalized, span).value;
    operands
}

/// Gives an array operand whose elements no native joiner renders a boxed-element copy.
///
/// The conversion consumes its source, so the operand's own array is retained first and left as
/// it is. Returns `None` for every other operand.
fn box_unrendered_elements(
    ctx: &mut LoweringContext<'_, '_>, operand: ValueId, ty: &PhpType, span: Span,
) -> Option<ValueId> {
    let ty = ty.codegen_repr();
    if !implode_elements_need_prelude(&ty) {
        return None;
    }
    let (op, boxed_ty) = match ty {
        PhpType::AssocArray { key, .. } => {
            (Op::HashToMixed, PhpType::AssocArray { key, value: Box::new(PhpType::Mixed) })
        }
        _ => (Op::ArrayToMixed, PhpType::Array(Box::new(PhpType::Mixed))),
    };
    let original = LoweredValue { value: operand, ir_type: ctx.builder.value_type(operand) };
    let source = crate::ir_lower::ownership::acquire_if_refcounted(ctx, original, Some(span));
    let boxed = ctx.emit_owned_value(
        op, vec![source.value], None, boxed_ty, op.default_effects(), Some(span),
    );
    crate::ir_lower::ownership::release_if_owned(ctx, original, Some(span));
    Some(root_evaluated_call_argument(ctx, boxed, span).value)
}
