//! Purpose:
//! Checks and converts, at the call site, an argument whose declared parameter type no narrower
//! guard covers: `Closure`, `callable`, the literal `false`, and unions that mix class-like,
//! `iterable` or array members with scalars (`string|iterable`, `Foo|int`).
//!
//! Called from:
//! - `call_arg_coercion::coerce_scalar_arg_to_param_storage_at_call`, which records the check.
//! - `call_arg_coercion::run_deferred_param_check`, which runs it in parameter order once every
//!   argument of the call was evaluated.
//!
//! Key details:
//! - Only user callees: php's internal functions word and raise their own errors.
//! - The refusal is raised from the callee's frame and names the call site, as php's is.
//! - php resolves a `callable` array or `Class::method` string in the CALLEE's scope, so this
//!   check leaves those spellings to the callee's entry check and refuses only what no scope
//!   could call.

use super::call_arg_coercion::{
    call_description_is_internal_method, defer_param_check, param_error_text,
    throw_runtime_class_binding_error, unbox_callable_param_storage,
};
use super::call_operand_owners::pin_evaluated_call_argument;
use super::enum_argument_guards::{accepts_type, release_checked_copy};
use super::*;
use crate::ir_lower::context::{DeferredObjectParamCheck, ParamCheckKind};

/// Whether by-value parameter `index` was written `Closure` or `?Closure`.
pub(super) fn param_declares_closure(sig: &FunctionSig, index: usize) -> bool {
    fn names_closure(hint: &TypeExpr) -> bool {
        match hint {
            TypeExpr::Named(name) => {
                name.as_str().trim_start_matches('\\').eq_ignore_ascii_case("Closure")
            }
            TypeExpr::Nullable(inner) => names_closure(inner),
            _ => false,
        }
    }
    !sig.ref_params.get(index).copied().unwrap_or(false)
        && sig.declared_params.get(index).copied().unwrap_or(false)
        && sig.param_type_exprs.get(index).and_then(Option::as_ref).is_some_and(names_closure)
}

/// The type parameter `index` was written with. A `Closure` parameter whose body reads it as a
/// value keeps the caller's value in a `mixed` slot (`Checker::callable_param_storage`), which
/// changes its storage and not what php accepts for it.
fn written_type(sig: &FunctionSig, index: usize) -> PhpType {
    let stored = sig.params[index].1.clone();
    if stored != PhpType::Mixed || !param_declares_closure(sig, index) {
        return stored;
    }
    let nullable = matches!(
        sig.param_type_exprs.get(index).and_then(Option::as_ref),
        Some(TypeExpr::Nullable(_))
    ) || sig.defaults.get(index).and_then(Option::as_ref)
        .is_some_and(|default| matches!(default.kind, ExprKind::Null));
    if nullable {
        PhpType::Union(vec![PhpType::Callable, PhpType::Void])
    } else {
        PhpType::Callable
    }
}

/// Whether the call being lowered binds a parameter written `Closure` of a user function, which
/// takes a Closure object and no other callable spelling.
pub(super) fn closure_param_is_exact(
    ctx: &LoweringContext<'_, '_>, sig: &FunctionSig, index: usize,
) -> bool {
    param_declares_closure(sig, index) && binds_user_signature(ctx, sig, index)
}

/// Whether the callee is a user function whose parameter `index` keeps this declaration in every
/// implementation the receiver can select.
fn binds_user_signature(
    ctx: &LoweringContext<'_, '_>, sig: &FunctionSig, index: usize,
) -> bool {
    let Some(description) = ctx.call_description.as_deref() else {
        return false;
    };
    if call_description_is_internal_method(ctx) {
        return false;
    }
    let exact = ctx.exact_binding_call_site.is_some()
        && ctx.exact_binding_call_site == ctx.call_site_span;
    exact || super::scalar_param_guards::overrides_keep_param_type(ctx, description, sig, index)
}

/// Whether a value of static type `source` always satisfies `declared` without a conversion.
fn source_satisfies(declared: &PhpType, source: &PhpType) -> bool {
    match source {
        PhpType::Union(members) => {
            !members.is_empty() && members.iter().all(|member| source_satisfies(declared, member))
        }
        PhpType::Callable => match declared {
            PhpType::Union(members) => members.iter().any(|member| member.is_callable_like()),
            _ => declared.is_callable_like(),
        },
        PhpType::DeclaredCallable => match declared {
            PhpType::Union(members) => members.contains(&PhpType::DeclaredCallable),
            _ => *declared == PhpType::DeclaredCallable,
        },
        PhpType::Void | PhpType::False => match declared {
            PhpType::Union(members) => members.contains(source),
            _ => declared == source,
        },
        _ => false,
    }
}

/// Whether this module checks parameter `index` for an argument of static type `source`;
/// `unproven` tells that the checker left the binding to the run.
fn needs_declared_check(
    ctx: &LoweringContext<'_, '_>, sig: &FunctionSig, index: usize, source: &PhpType,
    unproven: bool,
) -> bool {
    if index >= sig.params.len() {
        return false;
    }
    let declared = &written_type(sig, index);
    if sig.ref_params.get(index).copied().unwrap_or(false)
        || !sig.declared_params.get(index).copied().unwrap_or(false)
        || source.is_closure_object() && declared.codegen_repr() == PhpType::Callable
        || source_satisfies(declared, source)
    {
        return false;
    }
    let covered = match declared {
        PhpType::DeclaredCallable => true,
        PhpType::Union(members) if is_nullable_callable(members) => true,
        PhpType::False => unproven,
        PhpType::Union(members) if param_declares_closure(sig, index) => members.len() == 2,
        // A scalar union and a class-like union have guards of their own, and a union that names
        // `callable` is checked on entry to the callee.
        PhpType::Union(_) => {
            unproven
                && !declared.declares_callable()
                && !crate::types::param_binding::strict_scalar_declaration(declared)
                && crate::types::object_boundary::declared_param_boundary(declared).is_none()
        }
        _ => param_declares_closure(sig, index),
    };
    covered && binds_user_signature(ctx, sig, index)
}

/// Boxes `value` and records the check its declared parameter needs in the current call's frame,
/// or runs it at once when the call keeps no frame. `None` when another guard covers it.
pub(super) fn guard_declared_param(
    ctx: &mut LoweringContext<'_, '_>, sig: &FunctionSig, index: usize, value: LoweredValue,
    unproven: bool, span: Span,
) -> Option<LoweredValue> {
    if let Some(bound) = guard_throwable_previous(ctx, sig, index, value, span) {
        return Some(bound);
    }
    if let Some(bound) = guard_filter_callback(ctx, sig, index, value, span) {
        return Some(bound);
    }
    let source = ctx.builder.value_php_type(value.value);
    if !needs_declared_check(ctx, sig, index, &source, unproven) {
        return None;
    }
    let boxed = if matches!(value.ir_type, IrType::Heap(IrHeapKind::Mixed | IrHeapKind::Union)) {
        value
    } else {
        ctx.box_value_as_mixed(value, PhpType::Mixed, Some(span))
    };
    let check = DeferredObjectParamCheck {
        index, span, reference_local: None, kind: ParamCheckKind::Declared,
    };
    if defer_param_check(ctx, sig, check) {
        return Some(pin_evaluated_call_argument(ctx, boxed, span));
    }
    Some(run_declared_param_check(ctx, sig, index, boxed, span))
}

/// Checks the `?Throwable $previous` argument of php's own exception constructors. The compact
/// construction stores the operand as it is, so nothing later would name the argument.
fn guard_throwable_previous(
    ctx: &mut LoweringContext<'_, '_>, sig: &FunctionSig, index: usize, value: LoweredValue,
    span: Span,
) -> Option<LoweredValue> {
    let (name, declared) = sig.params.get(index)?;
    if name != "previous"
        || !matches!(
            ctx.call_description.as_deref(),
            Some("Exception::__construct" | "Error::__construct" | "ErrorException::__construct")
        )
    {
        return None;
    }
    let source = ctx.builder.value_php_type(value.value);
    let throwable = |ty: &PhpType| match ty {
        PhpType::Void => true,
        PhpType::Object(class) => {
            class.trim_start_matches('\\') == "Throwable"
                || super::object_element_join::object_class_is_a(ctx, class, "Throwable")
        }
        _ => false,
    };
    let proven = match &source {
        PhpType::Union(members) => members.iter().all(throwable),
        source => throwable(source),
    };
    if proven {
        return None;
    }
    let declared = declared.clone();
    let boxed = if matches!(value.ir_type, IrType::Heap(IrHeapKind::Mixed | IrHeapKind::Union)) {
        value
    } else {
        ctx.box_value_as_mixed(value, PhpType::Mixed, Some(span))
    };
    let (prefix, suffix) = param_error_text(ctx, sig, index, &declared, span);
    super::enum_argument_guards::guard_declared_callable_value(
        ctx, boxed, &declared, prefix, &suffix, span,
    );
    Some(boxed)
}

/// Checks the callback of `CallbackFilterIterator` and its recursive form, which take any
/// callable: php words the refusal with the reason the value is not one. Returns the descriptor
/// the parameter stores, or `None` when the value needs no check.
fn guard_filter_callback(
    ctx: &mut LoweringContext<'_, '_>, sig: &FunctionSig, index: usize, value: LoweredValue,
    span: Span,
) -> Option<LoweredValue> {
    let Some(description) = ctx.call_description.clone().filter(|description| {
        matches!(
            description.as_str(),
            "CallbackFilterIterator::__construct" | "RecursiveCallbackFilterIterator::__construct"
        )
    }) else {
        return None;
    };
    let source = ctx.builder.value_php_type(value.value);
    if !param_declares_closure(sig, index)
        || source == PhpType::Callable
        || source.is_closure_object()
    {
        return None;
    }
    let value = if matches!(value.ir_type, IrType::Heap(IrHeapKind::Mixed | IrHeapKind::Union)) {
        value
    } else {
        ctx.box_value_as_mixed(value, PhpType::Mixed, Some(span))
    };
    let temp = ctx.declare_hidden_temp(PhpType::Mixed);
    let copy = crate::ir_lower::ownership::acquire_if_refcounted(ctx, value, Some(span));
    store_value_into_temp(ctx, &temp, PhpType::Mixed, copy, span);
    let checked = Expr::new(ExprKind::Variable(temp.clone()), span);
    let call = |name: &str, args: Vec<Expr>| Expr::new(ExprKind::FunctionCall {
        name: Name::unqualified(name), args,
    }, span);
    let prefix = format!(
        "{description}(): Argument #{} (${}) must be a valid callback",
        index + 1, sig.params[index].0,
    );
    let pins = crate::ir_lower::expr::pin_in_flight_owners(ctx, &[value.value], span);
    let accepted = lower_expr(ctx, &call("is_callable", vec![checked.clone()]));
    let initialized = ctx.initialized_slots_snapshot();
    let ok = ctx.builder.create_named_block("filter.callback.ok", Vec::new());
    let bad = ctx.builder.create_named_block("filter.callback.bad", Vec::new());
    ctx.builder.terminate(Terminator::CondBr {
        cond: accepted.value, then_target: ok, then_args: Vec::new(),
        else_target: bad, else_args: Vec::new(),
    });
    ctx.builder.position_at_end(bad);
    // The helper always throws, with the reason php gives for the value.
    let refusal = call(crate::invalid_callback_prelude::INVALID_CALLBACK_HELPER_NAME, vec![
        checked, Expr::new(ExprKind::StringLiteral(prefix), span),
    ]);
    lower_expr(ctx, &refusal);
    if !ctx.builder.insertion_block_is_terminated() {
        ctx.builder.terminate(Terminator::Unreachable);
    }
    ctx.builder.position_at_end(ok);
    ctx.restore_initialized_slots(initialized);
    crate::ir_lower::expr::unpin_in_flight_owners(ctx, pins, span);
    release_checked_copy(ctx, &temp, span);
    Some(unbox_callable_param_storage(ctx, value, Some(span)))
}

/// Tests the boxed `value` against its declaration, throws php's `TypeError` when it refuses it,
/// and returns the operand to bind: a descriptor for `Closure`, the value php's weak conversion
/// selects for a union with scalar members, or the box unchanged.
pub(super) fn run_declared_param_check(
    ctx: &mut LoweringContext<'_, '_>, sig: &FunctionSig, index: usize, value: LoweredValue,
    span: Span,
) -> LoweredValue {
    let declared = written_type(sig, index);
    if let Some(key) = shared_acceptance_key(&declared) {
        // The test only borrows the box, and its body is the same at every site.
        let accepted = super::shared_param_checks::shared_acceptance(
            ctx, key, value, span,
            |checked| acceptance(&declared, checked, span).expect("a callable has a test"),
        );
        let initialized = ctx.initialized_slots_snapshot();
        let ok = ctx.builder.create_named_block("declared.param.ok", Vec::new());
        let bad = ctx.builder.create_named_block("declared.param.bad", Vec::new());
        ctx.builder.terminate(Terminator::CondBr {
            cond: accepted.value, then_target: ok, then_args: Vec::new(),
            else_target: bad, else_args: Vec::new(),
        });
        ctx.builder.position_at_end(bad);
        refuse(ctx, sig, index, value, span);
        ctx.builder.position_at_end(ok);
        ctx.restore_initialized_slots(initialized);
        return value;
    }
    let temp = ctx.declare_hidden_temp(PhpType::Mixed);
    let copy = crate::ir_lower::ownership::acquire_if_refcounted(ctx, value, Some(span));
    store_value_into_temp(ctx, &temp, PhpType::Mixed, copy, span);
    let checked = Expr::new(ExprKind::Variable(temp.clone()), span);
    let accepted = if crate::source::current_strict_types()
        && !declared.declares_callable()
    {
        crate::types::param_binding::runtime_strict_param_acceptance(&declared, &checked)
    } else {
        acceptance(&declared, &checked, span)
    };
    if let Some(accepted) = accepted {
        let pins = crate::ir_lower::expr::pin_in_flight_owners(ctx, &[value.value], span);
        let accepted = lower_expr(ctx, &accepted);
        let initialized = ctx.initialized_slots_snapshot();
        let ok = ctx.builder.create_named_block("declared.param.ok", Vec::new());
        let bad = ctx.builder.create_named_block("declared.param.bad", Vec::new());
        ctx.builder.terminate(Terminator::CondBr {
            cond: accepted.value, then_target: ok, then_args: Vec::new(),
            else_target: bad, else_args: Vec::new(),
        });
        ctx.builder.position_at_end(bad);
        release_checked_copy(ctx, &temp, span);
        refuse(ctx, sig, index, value, span);
        ctx.builder.position_at_end(ok);
        ctx.restore_initialized_slots(initialized);
        crate::ir_lower::expr::unpin_in_flight_owners(ctx, pins, span);
    }
    let converted = match declared {
        PhpType::Union(_) if !crate::source::current_strict_types() => {
            crate::types::param_binding::runtime_scalar_param_binding(&declared, &checked)
                .map(|binding| {
                    let bound = lower_expr(ctx, &binding);
                    ctx.box_value_as_mixed(bound, PhpType::Mixed, Some(span))
                })
        }
        _ => None,
    };
    release_checked_copy(ctx, &temp, span);
    match converted {
        Some(converted) => {
            super::ternary_cast::release_coerced_source_if_owned(ctx, value, Some(span));
            converted
        }
        None if sig.params[index].1 == PhpType::Callable => {
            unbox_callable_param_storage(ctx, value, Some(span))
        }
        None => value,
    }
}

/// The name of the shared test of a `callable` or `?callable` parameter.
fn shared_acceptance_key(declared: &PhpType) -> Option<&'static str> {
    match declared {
        PhpType::DeclaredCallable => Some("callable"),
        PhpType::Union(members) if is_nullable_callable(members) => Some("nullable_callable"),
        _ => None,
    }
}

/// The acceptance test of `declared`, with `callable` narrowed to what no scope could call.
fn acceptance(declared: &PhpType, checked: &Expr, span: Span) -> Option<Expr> {
    let nullable = match declared {
        PhpType::DeclaredCallable => false,
        PhpType::Union(members) if is_nullable_callable(members) => true,
        _ => return accepts_type(declared, checked, span),
    };
    let call = |name: &str, args: Vec<Expr>| Expr::new(ExprKind::FunctionCall {
        name: Name::unqualified(name), args,
    }, span);
    let join = |left: Expr, op: BinOp, right: Expr| Expr::new(ExprKind::BinaryOp {
        left: Box::new(left), op, right: Box::new(right),
    }, span);
    let literal = |kind| Expr::new(kind, span);
    // `[$object, 'method']` or `['Class', 'method']`: whether it names something callable depends
    // on the callee's scope. No scope could call any other array.
    let member = |index: i64| Expr::new(ExprKind::NullCoalesce {
        value: Box::new(Expr::new(ExprKind::ArrayAccess {
            array: Box::new(checked.clone()),
            index: Box::new(literal(ExprKind::IntLiteral(index))),
        }, span)),
        default: Box::new(literal(ExprKind::Null)),
    }, span);
    let pair = [
        join(
            call("count", vec![checked.clone()]),
            BinOp::StrictEq,
            literal(ExprKind::IntLiteral(2)),
        ),
        call("is_string", vec![member(1)]),
        join(
            call("is_string", vec![member(0)]),
            BinOp::Or,
            call("is_object", vec![member(0)]),
        ),
    ]
    .into_iter()
    .fold(call("is_array", vec![checked.clone()]), |pair, test| join(pair, BinOp::And, test));
    let method_name = join(
        call("is_string", vec![checked.clone()]),
        BinOp::And,
        call("str_contains", vec![
            checked.clone(), literal(ExprKind::StringLiteral("::".to_string())),
        ]),
    );
    let scoped = join(pair, BinOp::Or, method_name);
    let callable = join(scoped, BinOp::Or, call("is_callable", vec![checked.clone()]));
    Some(if nullable {
        join(call("is_null", vec![checked.clone()]), BinOp::Or, callable)
    } else {
        callable
    })
}

/// Whether a union is exactly `?callable`.
fn is_nullable_callable(members: &[PhpType]) -> bool {
    members.len() == 2
        && members.contains(&PhpType::DeclaredCallable)
        && members.contains(&PhpType::Void)
}

/// Raises the binding `TypeError` of parameter `index` for the refused `value` and terminates the
/// block: from the callee's frame when its declaration is known, from the call otherwise.
fn refuse(
    ctx: &mut LoweringContext<'_, '_>, sig: &FunctionSig, index: usize, value: LoweredValue,
    span: Span,
) {
    let declared = written_type(sig, index);
    let decl = call_arg_coercion::argument_declaration_span_at(ctx, span, index);
    if let (Some(decl), Some(callable)) = (decl, ctx.call_description.clone()) {
        let callable = super::scalar_param_guards::guard_callee_label(ctx, &callable);
        let prefix = format!(
            "{callable}(): Argument #{} (${}) must be of type {}, ",
            index + 1, sig.params[index].0,
            crate::types::diagnostic_names::php_property_type_name(&declared),
        );
        if super::shared_param_checks::throw_shared_refusal(ctx, value, &callable, &prefix, decl, span) {
            return;
        }
        let site = Expr::new(ExprKind::Null, span);
        throw_runtime_class_binding_error(ctx, value, &declared, &callable, sig, index, &site, decl);
        return;
    }
    let (prefix, suffix) = param_error_text(ctx, sig, index, &declared, span);
    crate::ir_lower::object_boundary_checks::throw_object_boundary_error(
        ctx, value, Expr::string_lit(prefix), &suffix, true, span,
    );
    if !ctx.builder.insertion_block_is_terminated() {
        ctx.builder.terminate(Terminator::Unreachable);
    }
}
