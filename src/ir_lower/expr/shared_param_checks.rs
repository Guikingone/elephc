//! Purpose:
//! The functions every call site of a declared parameter check shares: one probe telling whether a
//! value may be a `callable`, and one refusal per checked parameter.
//!
//! Called from:
//! - `declared_param_guards::run_declared_param_check`.
//!
//! Key details:
//! - A site costs two calls, whatever the test and the message need: both bodies are lowered once
//!   per function that needs them and `function::add_closures` keeps one copy per module. Their
//!   names are therefore derived from everything their bodies depend on.
//! - The refusal stands in for the callee's frame like every binding-error thunk. It takes the
//!   call's line after the arguments; the hidden argument count keeps that line out of the trace.

use super::*;
use std::hash::{Hash, Hasher};

/// Prefix of the functions this module registers; `function::add_closures` keeps the first of
/// each name.
pub(crate) const SHARED_THUNK_PREFIX: &str = "__elephc_bind_error_shared_";

type ThunkParams = Vec<(String, Option<TypeExpr>, Option<Expr>, bool)>;

/// One by-value thunk parameter.
fn param(name: &str, hint: TypeExpr, default: Option<Expr>) -> (String, Option<TypeExpr>, Option<Expr>, bool) {
    (name.to_string(), Some(hint), default, false)
}

/// The `mixed` type expression.
fn mixed() -> TypeExpr {
    TypeExpr::Named(Name::unqualified("mixed"))
}

/// Lowers the function `name` unless this body already registered it.
fn register(
    ctx: &mut LoweringContext<'_, '_>, name: &str, params: &ThunkParams,
    returns: Option<&TypeExpr>, body: &[Stmt], site: Span,
) {
    if ctx.closure_function(name).is_some() {
        return;
    }
    // The thunk's own body must not see the trace operands of the call being lowered.
    let trace = ctx.binding_trace.take();
    let scope = crate::types::nested_loop_storage_scope(&ctx.loop_storage_scope, site);
    crate::ir_lower::function::lower_closure_function(
        ctx, name, params, None, false, None, returns, body, &[], &[], &[], None, false, true,
        scope, false,
    );
    ctx.binding_trace = trace;
}

/// Whether the boxed `value` passes the acceptance test `accepts` builds for a variable, computed
/// by one shared function. `key` names the test; the value is only borrowed.
pub(super) fn shared_acceptance(
    ctx: &mut LoweringContext<'_, '_>, key: &str, value: LoweredValue, span: Span,
    accepts: impl FnOnce(&Expr) -> Expr,
) -> LoweredValue {
    let name = format!("{SHARED_THUNK_PREFIX}accepts_{key}");
    if ctx.closure_function(&name).is_none() {
        let checked = Expr::new(ExprKind::Variable("value".to_string()), span);
        let body = vec![crate::synthetic_class::s_return(accepts(&checked))];
        register(ctx, &name, &vec![param("value", mixed(), None)], Some(&TypeExpr::Bool), &body, span);
    }
    let data = ctx.intern_function_name(&name);
    ctx.emit_value(
        Op::Call, vec![value.value], Some(Immediate::Data(data)), PhpType::Bool,
        Op::Call.default_effects(), Some(span),
    )
}

/// Throws the binding `TypeError` `<prefix><type> given, called in FILE on line N` for the refused
/// `value` from a function shared by every call of this parameter written in the same file, and
/// terminates the block. Returns `false`, having emitted nothing, when php names no call site.
pub(super) fn throw_shared_refusal(
    ctx: &mut LoweringContext<'_, '_>, value: LoweredValue, callee: &str, prefix: &str, decl: Span,
    span: Span,
) -> bool {
    let called_in = ctx.called_in(span, span.line);
    let Some(call_site) = called_in.strip_suffix(&span.line.to_string()).filter(|_| span.line != 0)
    else {
        return false;
    };
    let (count, failing) = ctx.binding_trace.as_ref()
        .map_or((1, 0), |(operands, failing)| (operands.len(), *failing));
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (callee, prefix, call_site, count, failing).hash(&mut hasher);
    (decl.line, decl.col, format!("{:?}", decl.source_id())).hash(&mut hasher);
    let name = format!("{SHARED_THUNK_PREFIX}refusal_{:016x}", hasher.finish());
    if ctx.closure_function(&name).is_none() {
        let site = Span::new_in_source(decl.line, decl.col.max(1), decl.source_id());
        let mut params: ThunkParams =
            (0..count).map(|index| param(&format!("arg{index}"), mixed(), None)).collect();
        params.push(param("line", TypeExpr::Int, Some(Expr::new(ExprKind::IntLiteral(0), site))));
        params.push(param(crate::func_args::HIDDEN_ARGC_PARAM, TypeExpr::Int, None));
        let message = crate::synthetic_class::e_concat_all(vec![
            crate::synthetic_class::e_str(prefix),
            definite_argument_errors::refused_type_name(&format!("arg{failing}")),
            crate::synthetic_class::e_str(&format!(" given{call_site}")),
            crate::synthetic_class::e_var("line"),
        ]);
        let error = Expr::new(ExprKind::NewObject {
            class_name: Name::unqualified("TypeError"), args: vec![message],
        }, site);
        ctx.set_closure_display_label(&name, callee.to_string());
        register(ctx, &name, &params, None, &[crate::synthetic_class::s_throw(error)], site);
    }
    // Boxing consumes the refused argument when the expression owned it.
    let boxed = ctx.box_value_as_mixed(value, PhpType::Mixed, Some(span));
    let operand = definite_argument_errors::root_thunk_operand(ctx, boxed, span);
    let mut operands = definite_argument_errors::binding_trace_operands(ctx, span, &[operand]);
    operands.push(emit_i64_at_span(ctx, i64::from(span.line), span).value);
    operands.push(emit_i64_at_span(ctx, count as i64, span).value);
    let data = ctx.intern_function_name(&name);
    ctx.emit_void(
        Op::Call, operands, Some(Immediate::Data(data)), Op::Call.default_effects(), Some(span),
    );
    ctx.builder.terminate(Terminator::Unreachable);
    true
}
