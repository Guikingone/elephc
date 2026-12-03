//! Direct dispatch for `$object->$name(...)` when the receiver's class is known.
//!
//! The generic lowering builds a `[$object, $name]` callable array, resolves it at run time
//! and invokes it through a descriptor with boxed arguments. When the receiver is statically
//! an instance of a known class, the methods its name can select are few and known: each one
//! becomes an arm that compares the runtime name case-insensitively (as PHP's method lookup
//! does) and lowers the ordinary call `$object->method(...)` written through the AST. A name
//! that matches no arm keeps the generic path, so visibility from the calling scope, `__call`,
//! methods a subclass adds and every PHP error stay exactly as the generic path reports them.

use super::*;
use crate::parser::ast::{BinOp, StaticReceiver};

/// Arms above this count would grow every call site more than the descriptor path costs.
const MAX_DIRECT_ARMS: usize = 4;

/// One method the runtime name may select, and how to call it directly.
struct DirectArm {
    /// PHP's case-insensitive method key; comparing against it is ASCII case-insensitive.
    key: String,
    /// A static method reached through an instance, called on the receiver's exact class.
    static_class: Option<String>,
}

/// The arms and the merge type of one direct dispatch.
pub(super) struct DirectDispatchPlan {
    arms: Vec<DirectArm>,
    result_type: PhpType,
}

/// Lowers a dynamic method call through the planned direct arms.
///
/// `generic` lowers the unchanged descriptor path; it runs in the fallback arm only.
pub(super) fn lower_direct_dynamic_method_call(
    ctx: &mut LoweringContext<'_, '_>,
    plan: DirectDispatchPlan,
    receiver_name: &str,
    method_local: &str,
    args: &[Expr],
    expr: &Expr,
    generic: impl FnOnce(&mut LoweringContext<'_, '_>) -> LoweredValue,
) -> LoweredValue {
    let span = expr.span;
    let temp_name = ctx.declare_owned_hidden_temp(plan.result_type.clone());
    let split_initialized = ctx.initialized_slots_snapshot();
    let merge = ctx.builder.create_named_block("dynamic_method.merge", Vec::new());
    let join_split = crate::ir_lower::stmt::ExprBranchJoin::at_split(ctx);
    let mut join = crate::ir_lower::stmt::ExprBranchJoin::at_split(ctx);
    let mut reached: Vec<HashSet<LocalSlotId>> = Vec::new();

    for arm in &plan.arms {
        let then_block = ctx.builder.create_named_block("dynamic_method.direct", Vec::new());
        let next_block = ctx.builder.create_named_block("dynamic_method.next", Vec::new());
        let condition = method_name_matches(method_local, &arm.key, span);
        lower_condition(ctx, &condition, then_block, next_block);

        ctx.builder.position_at_end(then_block);
        ctx.restore_initialized_slots(split_initialized.clone());
        join.enter_arm(ctx);
        let call = direct_call_expr(receiver_name, arm, args, span);
        store_expr_into_temp(ctx, &temp_name, plan.result_type.clone(), &call, span);
        if !ctx.builder.insertion_block_is_terminated() {
            reached.push(ctx.initialized_slots_snapshot());
        }
        join.leave_arm(ctx);

        // The next comparison runs from the split point's facts, not the arm's.
        ctx.builder.position_at_end(next_block);
        ctx.restore_initialized_slots(split_initialized.clone());
        join_split.enter_arm(ctx);
    }

    join.enter_arm(ctx);
    let value = generic(ctx);
    store_value_into_temp(ctx, &temp_name, plan.result_type.clone(), value, span);
    if !ctx.builder.insertion_block_is_terminated() {
        reached.push(ctx.initialized_slots_snapshot());
    }
    join.leave_arm(ctx);

    join.finish(ctx, merge, span);
    let mut initialized = reached.into_iter();
    let merged = match initialized.next() {
        Some(first) => initialized.fold(first, |acc, arm| acc.intersection(&arm).copied().collect()),
        None => split_initialized,
    };
    ctx.restore_initialized_slots(merged);
    take_owned_temp(ctx, &temp_name, span)
}

/// Chooses the direct arms for a receiver, or `None` when the generic path must handle the call.
pub(super) fn direct_dispatch_plan(
    ctx: &LoweringContext<'_, '_>,
    receiver_type: &PhpType,
    method: &Expr,
    args: &[Expr],
) -> Option<DirectDispatchPlan> {
    let ExprKind::Variable(method_local) = &method.kind else {
        return None;
    };
    if ctx.local_type(method_local).codegen_repr() != PhpType::Str {
        return None;
    }
    let PhpType::Object(class_name) = receiver_type.codegen_repr() else {
        return None;
    };
    let class_name = class_name.trim_start_matches('\\').to_string();
    let info = ctx.classes.get(class_name.as_str())?;
    if info.is_internal || !args.iter().all(direct_arm_argument) {
        return None;
    }
    // No other class can stand behind the receiver, so its method table is the whole answer.
    let leaf = !ctx.classes.keys().any(|other| {
        php_symbol_key(other) != php_symbol_key(&class_name)
            && super::property_access::class_extends_class(ctx, other, &class_name)
    });

    let arg_types = args
        .iter()
        .map(|arg| super::merge_temps::materialized_expr_type_for_merge(ctx, arg))
        .collect::<Vec<_>>();
    let mut keys = info.methods.keys().cloned().collect::<Vec<_>>();
    keys.sort();
    let mut arms = Vec::new();
    let mut every_method_direct = true;
    let mut return_types = Vec::new();
    for key in keys {
        let sig = &info.methods[&key];
        if direct_arm_signature(sig, &arg_types)
            && info.method_visibilities.get(&key) == Some(&Visibility::Public)
            && !key.starts_with("__")
        {
            return_types.push(sig.return_type.clone());
            arms.push(DirectArm { key, static_class: None });
        } else {
            every_method_direct = false;
        }
    }
    if leaf {
        let mut static_keys = info.static_methods.keys().cloned().collect::<Vec<_>>();
        static_keys.sort();
        for key in static_keys {
            let sig = &info.static_methods[&key];
            if direct_arm_signature(sig, &arg_types)
                && info.static_method_visibilities.get(&key) == Some(&Visibility::Public)
                && !key.starts_with("__")
                && !info.methods.contains_key(&key)
            {
                return_types.push(sig.return_type.clone());
                arms.push(DirectArm { key, static_class: Some(class_name.clone()) });
            } else {
                every_method_direct = false;
            }
        }
    } else if !info.static_methods.is_empty() {
        every_method_direct = false;
    }
    if arms.is_empty() || arms.len() > MAX_DIRECT_ARMS {
        return None;
    }

    // When the arms cover every method the exact class has, the fallback can only throw
    // ("Call to undefined method"), so the merge keeps the arms' shared scalar type.
    let shared = return_types.first().map(PhpType::codegen_repr).filter(|first| {
        matches!(first, PhpType::Int | PhpType::Float | PhpType::Bool | PhpType::Str)
            && return_types.iter().all(|ty| ty.codegen_repr() == *first)
    });
    let result_type = match shared {
        Some(ty) if leaf && every_method_direct => ty,
        _ => PhpType::Mixed,
    };
    Some(DirectDispatchPlan { arms, result_type })
}

/// Accepts a signature an ordinary positional call can reach with arguments of these types.
///
/// The generic path coerces or rejects each argument at run time, under the caller's
/// `strict_types` mode. An arm only takes arguments that need no such conversion: their static
/// type already is the parameter's (or the parameter accepts any value), so the direct call
/// cannot observe a different value or skip a `TypeError`.
fn direct_arm_signature(sig: &FunctionSig, arg_types: &[PhpType]) -> bool {
    let argc = arg_types.len();
    let required = sig.defaults.iter().take_while(|default| default.is_none()).count();
    sig.variadic.is_none()
        && !sig.by_ref_return
        && !sig.ref_params.iter().any(|by_ref| *by_ref)
        && argc >= required.min(sig.params.len())
        && argc <= sig.params.len()
        && arg_types.iter().zip(&sig.params).enumerate().all(|(index, (arg, (_, param)))| {
            !sig.declared_params.get(index).copied().unwrap_or(true)
                || argument_needs_no_conversion(arg, param)
        })
}

/// Returns true when passing a value of static type `arg` to `param` converts nothing.
fn argument_needs_no_conversion(arg: &PhpType, param: &PhpType) -> bool {
    let arg = arg.codegen_repr();
    match param.codegen_repr() {
        PhpType::Mixed => true,
        PhpType::Int => arg == PhpType::Int,
        PhpType::Str => arg == PhpType::Str,
        PhpType::Bool => arg == PhpType::Bool,
        PhpType::Float => arg == PhpType::Float,
        _ => false,
    }
}

/// Accepts arguments that can be lowered once per arm without duplicating declarations.
///
/// Only one arm runs, but each arm lowers its own copy: a closure, a yield or an assignment
/// would be declared or ordered differently, so such calls stay on the generic path.
fn direct_arm_argument(arg: &Expr) -> bool {
    match &arg.kind {
        ExprKind::Variable(_)
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral(_)
        | ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_)
        | ExprKind::Null
        | ExprKind::ConstRef(_)
        | ExprKind::This => true,
        ExprKind::BinaryOp { left, right, .. } => direct_arm_argument(left) && direct_arm_argument(right),
        ExprKind::Negate(inner) | ExprKind::Not(inner) | ExprKind::BitNot(inner) => direct_arm_argument(inner),
        ExprKind::ArrayAccess { array, index } => {
            direct_arm_argument(array) && direct_arm_argument(index)
        }
        ExprKind::PropertyAccess { object, .. } => direct_arm_argument(object),
        _ => false,
    }
}

/// Builds `strcasecmp($name, 'key') === 0`, PHP's case-insensitive method-name match.
fn method_name_matches(method_local: &str, key: &str, span: Span) -> Expr {
    let compare = Expr::new(
        ExprKind::FunctionCall {
            name: crate::names::Name::unqualified("strcasecmp"),
            args: vec![
                Expr::new(ExprKind::Variable(method_local.to_string()), span),
                Expr::new(ExprKind::StringLiteral(key.to_string()), span),
            ],
        },
        span,
    );
    Expr::new(
        ExprKind::BinaryOp {
            left: Box::new(compare),
            op: BinOp::StrictEq,
            right: Box::new(Expr::new(ExprKind::IntLiteral(0), span)),
        },
        span,
    )
}

/// Builds the ordinary call one arm makes: `$receiver->key(...)` or `Class::key(...)`.
fn direct_call_expr(receiver_name: &str, arm: &DirectArm, args: &[Expr], span: Span) -> Expr {
    let kind = match &arm.static_class {
        Some(class) => ExprKind::StaticMethodCall {
            receiver: StaticReceiver::Named(crate::names::Name::from(class.clone())),
            method: arm.key.clone(),
            args: args.to_vec(),
        },
        None => ExprKind::MethodCall {
            object: Box::new(Expr::new(ExprKind::Variable(receiver_name.to_string()), span)),
            method: arm.key.clone(),
            args: args.to_vec(),
        },
    };
    Expr::new(kind, span)
}
