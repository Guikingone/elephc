//! Purpose:
//! Lowers a call whose argument the checker proved can never bind to its declared parameter
//! (`ThrowAccessKind::CallArgumentType`) into php's run-time behaviour: evaluate the receiver and
//! every argument in source order, then throw `TypeError`.
//!
//! Called from:
//! - `crate::ir_lower::expr::lower_expr_inner`
//!
//! Key details:
//! - php binds parameters when the call RUNS, so the build stands and the throw happens here.
//! - The message gets php's `, called in FILE on line N` clause, which only lowering can name:
//!   the checker has no file identity for a span, lowering has the path table. A callee php
//!   implements internally (a prelude stand-in such as GD's `imagepng()`) gets no clause.
//! - The call's value is null after the throw (dead code), like every statically thrown call.

use super::*;

/// Lowers `expr` when one of its arguments carries a deferred definite mismatch, else `None`.
pub(super) fn lower_definite_argument_mismatch(
    ctx: &mut LoweringContext<'_, '_>,
    expr: &Expr,
) -> Option<LoweredValue> {
    if ctx.throw_access_sites.is_empty() {
        return None;
    }
    let (receiver, args): (Option<&Expr>, &[Expr]) = match &expr.kind {
        ExprKind::FunctionCall { args, .. }
        | ExprKind::StaticMethodCall { args, .. }
        | ExprKind::NewObject { args, .. }
        | ExprKind::NewScopedObject { args, .. } => (None, args),
        ExprKind::MethodCall { object, args, .. } => (Some(object), args),
        // `$f(...)` and `(expr)(...)` bind in the callee when the call runs, like a named call.
        ExprKind::ClosureCall { args, .. } => (None, args),
        ExprKind::ExprCall { callee, args } => (Some(callee), args),
        _ => return None,
    };
    let scope = ctx.loop_storage_scope.clone();
    let (message, internal_callee, callee_decl, definite_for_every_implementation) = args.iter().find_map(|arg| {
        // Lowering builds its own throws (`new TypeError("...")`) with one span for the call and
        // its message. That span can be the refused argument's (`f($o::class)` raising on a null
        // `$o`), and reading the verdict again would lower the same throw for ever.
        if arg.span == expr.span {
            return None;
        }
        let inner = match &arg.kind {
            ExprKind::NamedArg { value, .. } => value,
            _ => arg,
        };
        // An unpacked literal (`...[0]`) or the argument list of `call_user_func_array(f, [0])`
        // records the mismatch on the element it binds.
        let elements: &[Expr] = match &inner.kind {
            ExprKind::Spread(spread) => match &spread.kind {
                ExprKind::ArrayLiteral(items) => items,
                _ => &[],
            },
            ExprKind::ArrayLiteral(items) => items,
            _ => &[],
        };
        [arg.span, inner.span]
            .into_iter()
            .chain(elements.iter().map(|element| element.span))
            .find_map(|span| {
            match ctx.throw_access_sites.get(&(scope.clone(), span)).map(|info| &info.kind) {
                Some(crate::types::ThrowAccessKind::CallArgumentType {
                    message,
                    internal_callee,
                    callee_decl,
                    implementations,
                }) => Some((message.clone(), *internal_callee, *callee_decl, implementations.is_empty())),
                _ => None,
            }
        })
    })?;
    // Some implementation accepts the argument: the class-id ladder binds it in the one that runs.
    if !definite_for_every_implementation {
        return None;
    }
    if let Some(receiver) = receiver {
        let value = lower_expr(ctx, receiver);
        crate::ir_lower::ownership::release_if_owned(ctx, value, Some(receiver.span));
    }
    // php binds the parameter inside the callee: the error carries the callee's frame and the line
    // of the parameter that refused the argument.
    let decl = if internal_callee { None } else { refusing_parameter_site(&message).or(callee_decl) };
    if let Some(decl) = decl {
        if lower_through_callee_frame(ctx, expr, args, &message, decl).is_some() {
            return Some(throwing_call_placeholder(ctx, expr));
        }
    }
    let operands = call_arg_coercion::lower_args_with_signature(ctx, None, args);
    nullable_method_calls::release_owned_call_arg_temporaries(
        ctx,
        &operands,
        None,
        &ReturnArgAlias::None,
        expr.span,
    );
    // php names no call site for a function it implements internally (`imagepng(123)`).
    let message = if internal_callee {
        message
    } else {
        format!("{}{}", with_php_callee(ctx, &message), ctx.called_in_by(expr.span, expr.span, expr.span.line))
    };
    crate::ir_lower::stmt::lower_throw_access_class_expr(
        ctx,
        "TypeError",
        &message,
        decl.unwrap_or(expr.span),
    );
    Some(throwing_call_placeholder(ctx, expr))
}

/// Where the parameter a binding error names (`C::m(): Argument #2 ...`) is declared, when its
/// callee was written in the program. A position past the last parameter was collected by the
/// variadic one, which is always last.
fn refusing_parameter_site(message: &str) -> Option<Span> {
    let (callee, refusal) = message.split_once("(): Argument #")?;
    let position: usize = refusal.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    (0..position)
        .rev()
        .find_map(|index| super::scalar_param_guards::param_decl_site(callee, index))
        .filter(|site| site.is_from_source())
}

/// The never-reached result of a call that throws, typed as the code consuming it expects: a `new`
/// expression as its object, a function call as the function's return type, any other call as a
/// boxed value every later conversion accepts.
fn throwing_call_placeholder(ctx: &mut LoweringContext<'_, '_>, expr: &Expr) -> LoweredValue {
    let result_type = match &expr.kind {
        ExprKind::NewObject { class_name, .. } => {
            PhpType::Object(class_name.as_str().trim_start_matches('\\').to_string())
        }
        ExprKind::FunctionCall { name, .. } => {
            super::call_return_types::call_return_type(ctx, name.as_str().trim_start_matches('\\'), &[])
        }
        _ => PhpType::Void,
    };
    let result_type = if matches!(result_type, PhpType::Never) { PhpType::Void } else { result_type };
    crate::ir_lower::stmt::thrown_call_placeholder(ctx, result_type, expr.span)
}

/// `text`, a binding error starting with its callee, with that callee under the name php prints: the
/// checker writes an anonymous class under the ordinal it is compiled as.
pub(super) fn with_php_callee(ctx: &LoweringContext<'_, '_>, text: &str) -> String {
    match text.split_once("(): ") {
        Some((callee, refusal)) => {
            format!("{}(): {refusal}", super::scalar_param_guards::guard_callee_label(ctx, callee))
        }
        None => text.to_string(),
    }
}

/// Names the file the call was written in: the entry script's path for the root source, or the
/// included/autoloaded file's recorded path.
pub(super) fn call_site_file(ctx: &LoweringContext<'_, '_>, span: Span) -> String {
    ctx.call_file(span)
}

/// Name prefix of the generated functions that raise a binding `TypeError` in the callee's frame.
pub(crate) const BIND_ERROR_THUNK_PREFIX: &str = "__elephc_bind_error_";

/// Lowers a definite argument `TypeError` of a user function the way php raises it: inside the
/// callee (see [`call_binding_error_thunk`]).
///
/// `None` keeps the call-site throw for shapes the thunk cannot mirror (named or spread
/// arguments).
fn lower_through_callee_frame(
    ctx: &mut LoweringContext<'_, '_>,
    expr: &Expr,
    args: &[Expr],
    message: &str,
    decl: Span,
) -> Option<LoweredValue> {
    if args.is_empty()
        || args.iter().any(|arg| matches!(arg.kind, ExprKind::NamedArg { .. } | ExprKind::Spread(_)))
    {
        return None;
    }
    let (callee_label, _) = message.split_once("(): ")?;
    // The frame keeps the compiled `class@anonymous#N::m`; the message prints php's name for it.
    let shown = with_php_callee(ctx, message);
    let full_message = format!("{shown}{}", ctx.called_in_by(expr.span, expr.span, expr.span.line));
    // Every evaluated argument is boxed into a fresh owned cell the throwing thunk only borrows.
    // Rooting each in a synthetic local registered as a call-operand owner lets the unwinder that
    // carries the thrown TypeError release them, instead of leaking one box per argument.
    let operands: Vec<crate::ir::ValueId> = args
        .iter()
        .map(|arg| {
            let value = lower_expr(ctx, arg);
            let boxed = ctx.box_value_as_mixed(value, PhpType::Mixed, Some(arg.span));
            root_thunk_operand(ctx, boxed, arg.span)
        })
        .collect();
    Some(call_binding_error_thunk(ctx, expr.span, callee_label, &full_message, decl, &operands))
}

/// Roots an owned boxed operand of a binding-error thunk in a synthetic local registered as a
/// call-operand owner, so the unwinder carrying the thrown `TypeError` releases it, and returns
/// the value the thunk is called with. A borrowed box needs no owner.
pub(super) fn root_thunk_operand(
    ctx: &mut LoweringContext<'_, '_>,
    boxed: LoweredValue,
    span: Span,
) -> crate::ir::ValueId {
    if !ctx.value_is_owning_temporary(boxed) {
        return boxed.value;
    }
    let slot = ctx.declare_synthetic_php_local(PhpType::Mixed);
    store_value_into_temp(ctx, &slot, PhpType::Mixed, boxed, span);
    register_owned_call_operand(ctx, ctx.local_slots[&slot], span);
    ctx.load_local(&slot, Some(span)).value
}

/// Raises a binding `TypeError` from a generated function named and located like the callee, so
/// the exception carries php's callee frame (`#0 F(3): f('x')`, `thrown in F on line
/// <declaration>`). The thunk takes one `mixed` parameter per operand and throws; the call site
/// only calls it. Operands must already be boxed `mixed` values.
pub(super) fn call_binding_error_thunk(
    ctx: &mut LoweringContext<'_, '_>,
    call_span: Span,
    callee_label: &str,
    full_message: &str,
    decl: Span,
    operands: &[crate::ir::ValueId],
) -> LoweredValue {
    let site = Span::new_in_source(decl.line, decl.col.max(1), decl.source_id());
    let message = Expr::new(ExprKind::StringLiteral(full_message.to_string()), site);
    let name = register_binding_error_thunk(ctx, callee_label, message, decl, operands.len());
    call_registered_binding_error_thunk(ctx, call_span, &name, operands)
}

/// Registers a binding-error thunk whose `TypeError` message is `message_expr` (it may read the
/// thunk's `$arg0..`), named and located like the callee, and returns its function name.
pub(super) fn register_binding_error_thunk(
    ctx: &mut LoweringContext<'_, '_>,
    callee_label: &str,
    message_expr: Expr,
    decl: Span,
    param_count: usize,
) -> String {
    // A deferred binding lists every argument of the call in the callee's frame.
    let param_count = match (&ctx.binding_trace, param_count) {
        (Some((operands, _)), 1) => operands.len(),
        _ => param_count,
    };
    // The thunk's own body lowering must not see the call's trace.
    let trace = ctx.binding_trace.take();
    let name = register_binding_error_thunk_body(ctx, callee_label, message_expr, decl, param_count);
    ctx.binding_trace = trace;
    name
}

fn register_binding_error_thunk_body(
    ctx: &mut LoweringContext<'_, '_>,
    callee_label: &str,
    message_expr: Expr,
    decl: Span,
    param_count: usize,
) -> String {
    let site = Span::new_in_source(decl.line, decl.col.max(1), decl.source_id());
    let params: Vec<(String, Option<crate::parser::ast::TypeExpr>, Option<Expr>, bool)> =
        (0..param_count)
            .map(|index| {
                (
                    format!("arg{index}"),
                    Some(crate::parser::ast::TypeExpr::Named(crate::names::Name::unqualified("mixed"))),
                    None,
                    false,
                )
            })
            .collect();
    let error = Expr::new(
        ExprKind::NewObject {
            class_name: crate::names::Name::unqualified("TypeError"),
            args: vec![message_expr],
        },
        site,
    );
    let body = vec![crate::synthetic_class::s_throw(error)];
    let name = format!("{}{}", BIND_ERROR_THUNK_PREFIX, ctx.next_closure_name());
    ctx.set_closure_display_label(&name, callee_label.to_string());
    let loop_storage_scope = crate::types::nested_loop_storage_scope(&ctx.loop_storage_scope, site);
    let _signature = crate::ir_lower::function::lower_closure_function(
        ctx,
        &name,
        &params,
        None,
        false,
        None,
        None,
        &body,
        &[],
        &[],
        &[],
        None,
        false,
        true,
        loop_storage_scope,
        false,
    );
    name
}

/// Calls a registered binding-error thunk with its boxed operands and yields the void placeholder.
pub(super) fn call_registered_binding_error_thunk(
    ctx: &mut LoweringContext<'_, '_>,
    call_span: Span,
    name: &str,
    operands: &[crate::ir::ValueId],
) -> LoweredValue {
    let data = ctx.intern_function_name(name);
    let operands = binding_trace_operands(ctx, call_span, operands);
    ctx.emit_void(
        Op::Call,
        operands,
        Some(Immediate::Data(data)),
        Op::Call.default_effects(),
        Some(call_span),
    );
    let void_type = crate::ir_lower::context::value_ir_type(&PhpType::Void);
    let placeholder = ctx
        .builder
        .emit_with_effects(
            Op::ConstNull,
            Vec::new(),
            None,
            void_type,
            PhpType::Void,
            Ownership::NonHeap,
            Op::ConstNull.default_effects(),
            Some(call_span),
        )
        .expect("const_null produces a value");
    LoweredValue { value: placeholder, ir_type: void_type }
}

/// The operands a binding-error thunk is called with: the refused one alone, or every argument of
/// the call in parameter order when the call published them for the trace.
pub(super) fn binding_trace_operands(
    ctx: &mut LoweringContext<'_, '_>,
    call_span: Span,
    operands: &[crate::ir::ValueId],
) -> Vec<crate::ir::ValueId> {
    match ctx.binding_trace.clone() {
        Some((all, failing)) if operands.len() == 1 => {
            // Every other argument, boxed on this failure path only, in parameter order.
            (0..all.len())
                .map(|index| {
                    if index == failing {
                        return operands[0];
                    }
                    let lowered = lowered_value_from_id(ctx, all[index]);
                    let boxed = ctx.box_value_as_mixed(lowered, PhpType::Mixed, Some(call_span));
                    root_thunk_operand(ctx, boxed, call_span)
                })
                .collect::<Vec<_>>()
        }
        _ => operands.to_vec(),
    }
}

/// The per-implementation verdicts of a call whose argument only SOME implementations of the
/// method refuse: the lower-cased declaring class and the `TypeError` message its own parameter
/// raises (`None` where it accepts the argument). `None` when the site records no such split.
pub(super) fn implementation_mismatches(
    ctx: &LoweringContext<'_, '_>,
    args: &[Expr],
) -> Option<Vec<(String, Option<String>)>> {
    let scope = ctx.loop_storage_scope.clone();
    args.iter().find_map(|arg| {
        let inner = match &arg.kind {
            ExprKind::NamedArg { value, .. } => value,
            _ => arg,
        };
        [arg.span, inner.span].into_iter().find_map(|span| {
            match ctx.throw_access_sites.get(&(scope.clone(), span)).map(|info| &info.kind) {
                Some(crate::types::ThrowAccessKind::CallArgumentType { implementations, .. })
                    if !implementations.is_empty() =>
                {
                    Some(implementations.clone())
                }
                _ => None,
            }
        })
    })
}

/// Throws one implementation's binding `TypeError` in place of its call: the arguments were
/// evaluated by the caller's ladder only for the receiver, so they are evaluated here (php
/// evaluates them before it binds), then the error carries php's `called in` clause. Yields a
/// placeholder of the call's result type for the join block.
pub(super) fn lower_implementation_mismatch(
    ctx: &mut LoweringContext<'_, '_>,
    expr: &Expr,
    args: &[Expr],
    message: &str,
    result_type: PhpType,
) -> LoweredValue {
    let operands = call_arg_coercion::lower_args_with_signature(ctx, None, args);
    nullable_method_calls::release_owned_call_arg_temporaries(
        ctx,
        &operands,
        None,
        &ReturnArgAlias::None,
        expr.span,
    );
    let shown = with_php_callee(ctx, message);
    let message = format!("{shown}{}", ctx.called_in_by(expr.span, expr.span, expr.span.line));
    crate::ir_lower::stmt::lower_throw_access_class_expr_as(
        ctx,
        "TypeError",
        &message,
        refusing_parameter_site(&shown).unwrap_or(expr.span),
        result_type,
    )
}

/// Registers the thunk an `Op::ArgumentMixedToInt` / `ArgumentMixedToFloat` failure calls: its
/// `TypeError` message names the RUN-TIME type of its single operand
/// (`<prefix><type> given<tail>`), and it carries the callee's frame like the definite case.
/// `get_debug_type` spells the type as php's argument errors do, except a resource
/// (`resource (stream)`), which `explode` cuts back to `resource`.
pub(super) fn register_runtime_type_binding_thunk(
    ctx: &mut LoweringContext<'_, '_>,
    callee_label: &str,
    prefix: &str,
    tail: &str,
    decl: Span,
) -> String {
    use crate::synthetic_class::{e_concat_all, e_str};
    let failing = ctx.binding_trace.as_ref().map_or(0, |(_, failing)| *failing);
    let given = refused_type_name(&format!("arg{failing}"));
    let message = e_concat_all(vec![e_str(prefix), given, e_str(&format!(" given{tail}"))]);
    register_binding_error_thunk(ctx, callee_label, message, decl, 1)
}

/// The type php names for the refused value held in the variable `argument`: a boolean by its
/// value (`true given`), every other type by its debug name.
pub(super) fn refused_type_name(argument: &str) -> Expr {
    use crate::synthetic_class::{e_bool, e_call, e_index, e_int, e_match, e_str, e_var};
    e_match(
        e_var(argument),
        vec![
            (vec![e_bool(true)], e_str("true")),
            (vec![e_bool(false)], e_str("false")),
        ],
        Some(e_index(
            e_call("explode", vec![e_str(" "), e_call("get_debug_type", vec![e_var(argument)])]),
            e_int(0),
        )),
    )
}
