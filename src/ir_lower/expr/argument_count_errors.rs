//! Purpose:
//! Throws PHP's `ArgumentCountError` where a call binds too few arguments: short unpacked
//! arrays and `ReflectionMethod`/`ReflectionFunction` invocations of a known target.
//!
//! Called from:
//! - The spread guards of `positional_spreads` and `named_spreads`.
//! - `reflection_method_calls` and `reflection_class_calls`.
//!
//! Key details:
//! - Nothing of the callee runs: the throw replaces the call.
//! - PHP reports the line of the missing parameter's declaration, not the call's.

use crate::parser::ast::{BinOp, Expr, ExprKind};
use crate::span::Span;

use super::*;

/// Terminates the current block by throwing `ArgumentCountError` with `message`, reported at the
/// declaration of parameter `missing` of `callee` when it is known and at `span` otherwise.
pub(super) fn throw_argument_count_error(
    ctx: &mut LoweringContext<'_, '_>,
    callee: Option<&str>,
    missing: usize,
    message: String,
    span: Span,
) {
    let span = callee
        .and_then(|callee| super::scalar_param_guards::param_decl_site(callee, missing))
        .unwrap_or(span);
    let exception = Expr::new(
        ExprKind::NewObject {
            class_name: Name::unqualified("ArgumentCountError"),
            args: vec![Expr::new(ExprKind::StringLiteral(message), span)],
        },
        span,
    );
    let exception = lower_expr(ctx, &exception);
    ctx.builder.terminate(Terminator::Throw { value: exception.value });
}

/// The number of leading parameters of `sig` a call must bind.
pub(super) fn required_count(sig: &FunctionSig) -> usize {
    let regular = crate::types::call_args::regular_param_count(sig);
    sig.defaults[..regular.min(sig.defaults.len())]
        .iter()
        .rposition(Option::is_none)
        .map_or(0, |last| last + 1)
}

/// PHP's message for a user function or method given `passed` arguments by reflection.
fn too_few_message(callee: &str, sig: &FunctionSig, passed: usize) -> String {
    let required = required_count(sig);
    let bound = if required < crate::types::call_args::regular_param_count(sig) {
        "at least"
    } else {
        "exactly"
    };
    format!(
        "Too few arguments to function {}(), {passed} passed and {bound} {required} expected",
        callee.trim_start_matches('\\'),
    )
}

/// Returns whether plain positional `args` leave a required parameter of `sig` unbound.
fn lacks_required_positionals(sig: &FunctionSig, args: &[Expr]) -> bool {
    args.len() < required_count(sig)
        && !args.iter().any(is_spread_arg)
        && !crate::types::call_args::has_named_args(args)
}

/// Evaluates an expression for its side effects only.
fn discard_value(ctx: &mut LoweringContext<'_, '_>, expr: &Expr) {
    let value = lower_expr(ctx, expr);
    if ctx.value_is_owning_temporary(value) {
        crate::ir_lower::ownership::release_if_owned(ctx, value, Some(expr.span));
    }
}

/// Lowers a reflected invocation whose written arguments cannot satisfy `sig`: the receiver and
/// the arguments are evaluated, then the error is thrown. Returns `None` when they can.
pub(super) fn reject_short_reflected_invoke(
    ctx: &mut LoweringContext<'_, '_>,
    callee: &str,
    sig: &FunctionSig,
    receiver: Option<&Expr>,
    args: &[Expr],
    expr: &Expr,
) -> Option<LoweredValue> {
    if !lacks_required_positionals(sig, args) {
        return None;
    }
    let result = lower_boxed_null(ctx, expr);
    for evaluated in receiver.into_iter().chain(args) {
        discard_value(ctx, evaluated);
    }
    let message = too_few_message(callee, sig, args.len());
    throw_argument_count_error(ctx, Some(callee), args.len(), message, expr.span);
    Some(result)
}

/// Guards an `invokeArgs()` whose argument list is only known at run time: a list shorter than
/// the required parameters throws here, anything else falls through to the run-time forwarder.
///
/// Only a plain variable is read, so the forwarder evaluates the same expressions once.
pub(super) fn guard_reflected_argument_list(
    ctx: &mut LoweringContext<'_, '_>,
    callee: &str,
    sig: &FunctionSig,
    receiver: Option<&Expr>,
    list: &Expr,
    span: Span,
) {
    if !matches!(list.kind, ExprKind::Variable(_)) {
        return;
    }
    let call = |name: &str| {
        Expr::new(
            ExprKind::FunctionCall { name: Name::unqualified(name), args: vec![list.clone()] },
            span,
        )
    };
    for passed in 0..required_count(sig) {
        let has_count = Expr::new(
            ExprKind::BinaryOp {
                left: Box::new(call("count")),
                op: BinOp::StrictEq,
                right: Box::new(Expr::new(ExprKind::IntLiteral(passed as i64), span)),
            },
            span,
        );
        let short = Expr::new(
            ExprKind::BinaryOp {
                left: Box::new(has_count),
                op: BinOp::And,
                right: Box::new(call("array_is_list")),
            },
            span,
        );
        let short = lower_expr(ctx, &short);
        let throws = ctx.builder.create_named_block("reflect.args.short", Vec::new());
        let ok = ctx.builder.create_named_block("reflect.args.ok", Vec::new());
        ctx.builder.terminate(Terminator::CondBr {
            cond: short.value,
            then_target: throws,
            then_args: Vec::new(),
            else_target: ok,
            else_args: Vec::new(),
        });
        ctx.builder.position_at_end(throws);
        if let Some(receiver) = receiver {
            discard_value(ctx, receiver);
        }
        let message = too_few_message(callee, sig, passed);
        throw_argument_count_error(ctx, Some(callee), passed, message, span);
        ctx.builder.position_at_end(ok);
    }
}
