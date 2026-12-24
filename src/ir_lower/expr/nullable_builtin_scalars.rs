//! Purpose:
//! Keeps a run-time `null` null for the `?int`, `?float` and `?bool` parameters of builtins.
//!
//! Called from:
//! - `super::array_builtin_args::lower_builtin_call_args()` (argument binding).
//! - `super::function_calls::emit_builtin_call_value_with_target()` (call emission).
//!
//! Key details:
//! - A builtin's codegen signature types a nullable scalar as the plain scalar, so converting a
//!   null argument at binding time turned it into `0`, `0.0` or `false` (`substr($s, 1, $n)`
//!   returned `""` for a null `$n`).
//! - Such an argument is bound unconverted and branched on once: a `mktime()` field resolves to
//!   an `int` before the single call; any other builtin emits its call once per arm. Backends
//!   never see a null-bearing operand. Arguments are evaluated once, before the branch.

use super::*;
use elephc_builtin_contract::TypeSpec;

use crate::builtins::semantics::LoweredBuiltinValue;

/// Whether `name` is `mktime()`/`gmmktime()` under any of its spellings (the checker rewrites the
/// calls to the `__elephc_*_raw` builtins).
fn is_mktime(name: &str) -> bool {
    matches!(name, "mktime" | "gmmktime" | "__elephc_mktime_raw" | "__elephc_gmmktime_raw")
}

/// The scalar a nullable parameter converts its non-null values to. `mktime()`, `gmmktime()`,
/// `localtime()`, `fgets()`, `fwrite()` and `file_get_contents()` take `?int` in php although their contract says `int`.
fn nullable_scalar(name: &str, index: usize, ty: &TypeSpec) -> Option<PhpType> {
    let php_only = match name {
        _ if is_mktime(name) => index > 0,
        "file_get_contents" => index == 4,
        "localtime" => index == 0,
        "fgets" => index == 1,
        "fwrite" | "fputs" => index == 2,
        _ => false,
    };
    if php_only {
        return Some(PhpType::Int);
    }
    match ty {
        TypeSpec::NullableInt => Some(PhpType::Int),
        TypeSpec::Nullable(inner) => match inner {
            TypeSpec::Int => Some(PhpType::Int),
            TypeSpec::Float => Some(PhpType::Float),
            TypeSpec::Bool => Some(PhpType::Bool),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a value of this storage type may hold a run-time null.
fn may_be_runtime_null(ty: &PhpType) -> bool {
    matches!(ty.codegen_repr(), PhpType::Mixed | PhpType::Union(_) | PhpType::TaggedScalar)
}

/// Returns a signature binding every possibly-null argument of a nullable scalar parameter
/// unconverted, or `None` when the call has none.
pub(super) fn keep_runtime_nulls(
    ctx: &mut LoweringContext<'_, '_>,
    name: &str,
    sig: Option<&FunctionSig>,
    args: &[Expr],
) -> Option<FunctionSig> {
    if args.iter().any(is_spread_arg) {
        return None;
    }
    let sig = sig?;
    let def = crate::builtins::registry::lookup(&php_symbol_key(name.trim_start_matches('\\')))?;
    let mut refined: Option<FunctionSig> = None;
    for (position, arg) in args.iter().enumerate() {
        let (slot, value) = match &arg.kind {
            ExprKind::NamedArg { name, value } => (
                sig.params.iter().position(|(parameter, _)| parameter == name),
                value.as_ref(),
            ),
            _ => (Some(position), arg),
        };
        let Some(slot) = slot else { continue };
        let Some(param) = def.spec.params.get(slot) else { continue };
        if param.by_ref || nullable_scalar(def.name, slot, &param.ty).is_none() {
            continue;
        }
        if !matches!(sig.params.get(slot), Some((_, PhpType::Int | PhpType::Float | PhpType::Bool))) {
            continue;
        }
        let ty = super::merge_temps::materialized_expr_type_for_merge(ctx, value);
        // A variable or call that can only be null is converted like any other; the literal
        // `null` is the one spelling the backends already read as the default.
        let null_only = ty == PhpType::Void && !matches!(value.kind, ExprKind::Null);
        if null_only || may_be_runtime_null(&ty) {
            refined.get_or_insert_with(|| sig.clone()).params[slot].1 = PhpType::Mixed;
        }
    }
    refined
}

/// Lowers one registry builtin call whose operands may be null at run time.
///
/// The `mktime()` family replaces a null field by the current one, a plain `int`, so each operand
/// is resolved on its own into an `int` and the call is emitted once. Every other builtin with a
/// nullable scalar parameter is split on the first possibly-null one: the call is emitted twice,
/// once with the null spelled for the backend. `date_sunrise()` and `date_sunset()` take four
/// `?float` and are not handled: a null coordinate differs from php (elephc-k2re).
pub(super) fn lower_splitting_nulls(
    ctx: &mut LoweringContext<'_, '_>,
    def: &'static crate::builtins::registry::BuiltinDef,
    mut operands: Vec<crate::ir::ValueId>,
    php_type: &PhpType,
    span: Span,
) -> LoweredBuiltinValue {
    if is_mktime(def.name) {
        for index in 1..operands.len() {
            operands[index] = resolve_mktime_field(ctx, def, operands[index], index, span);
        }
        return lower_call(ctx, def, &operands, php_type, span);
    }
    let split = operands.iter().enumerate().find_map(|(index, operand)| {
        let param = def.spec.params.get(index).filter(|param| !param.by_ref)?;
        // `touch()` reads its tagged `?int` operands itself.
        if def.name == "touch" {
            return None;
        }
        let target = nullable_scalar(def.name, index, &param.ty)?;
        let ty = ctx.builder.value_php_type(*operand);
        // A literal `null` most backends read themselves; these reject it.
        let rejected_null = ty == PhpType::Void && needs_replacement(def.name, index, operands.len());
        (may_be_runtime_null(&ty) || rejected_null).then_some((index, target, rejected_null))
    });
    let Some((index, target, literal_null)) = split else {
        return lower_call(ctx, def, &operands, php_type, span);
    };
    if literal_null {
        let operands = null_operands(ctx, &operands, index, def.name, span);
        return lower_call(ctx, def, &operands, php_type, span);
    }
    let value = operands[index];
    let value = LoweredValue { value, ir_type: ctx.builder.value_type(value) };
    let result = branch_on_null(
        ctx,
        value,
        php_type,
        span,
        |ctx| {
            let call = null_operands(ctx, &operands, index, def.name, span);
            let result = lower_call(ctx, def, &call, php_type, span);
            LoweredValue { value: result.value, ir_type: ctx.builder.value_type(result.value) }
        },
        |ctx| {
            let mut call = operands.clone();
            call[index] = convert_non_null(ctx, value, &target, span).value;
            let result = lower_call(ctx, def, &call, php_type, span);
            LoweredValue { value: result.value, ir_type: ctx.builder.value_type(result.value) }
        },
    );
    LoweredBuiltinValue { value: result.value }
}

/// Converts the non-null value of a nullable scalar argument to the scalar its parameter takes.
/// This is the one place these arguments are converted.
///
/// The argument is only borrowed: the builtin call releases its operands itself, after the merge.
/// Releasing the box here as well freed it twice.
fn convert_non_null(
    ctx: &mut LoweringContext<'_, '_>,
    value: LoweredValue,
    target: &PhpType,
    span: Span,
) -> LoweredValue {
    ctx.with_borrowed_write_operand(|ctx| match target {
        PhpType::Float => coerce_to_float_at_span(ctx, value, Some(span)),
        PhpType::Bool => lower_truthy_bool(ctx, value, Some(span)),
        _ => coerce_to_int_at_span(ctx, value, Some(span)),
    })
}

/// Resolves one `mktime()` field into a plain `int`: the argument, or the current date field where
/// it is null.
fn resolve_mktime_field(
    ctx: &mut LoweringContext<'_, '_>,
    def: &'static crate::builtins::registry::BuiltinDef,
    operand: crate::ir::ValueId,
    index: usize,
    span: Span,
) -> crate::ir::ValueId {
    let ty = ctx.builder.value_php_type(operand);
    if ty == PhpType::Void {
        return current_date_field(ctx, def.name, index, span).value;
    }
    if !may_be_runtime_null(&ty) {
        return operand;
    }
    let value = LoweredValue { value: operand, ir_type: ctx.builder.value_type(operand) };
    branch_on_null(
        ctx,
        value,
        &PhpType::Int,
        span,
        |ctx| current_date_field(ctx, def.name, index, span),
        |ctx| convert_non_null(ctx, value, &PhpType::Int, span),
    )
    .value
}

/// Reads the current value of one `mktime()` field, in UTC for `gmmktime()`.
fn current_date_field(
    ctx: &mut LoweringContext<'_, '_>,
    name: &str,
    index: usize,
    span: Span,
) -> LoweredValue {
    let format = ["G", "i", "s", "n", "j", "Y"][index];
    let formatter = if name.contains("gmmktime") { "gmdate" } else { "date" };
    let call = Expr::new(
        ExprKind::FunctionCall {
            name: crate::names::Name::unqualified(formatter),
            args: vec![Expr::new(ExprKind::StringLiteral(format.to_string()), span)],
        },
        span,
    );
    let text = super::lower_expr(ctx, &call);
    coerce_to_int_at_span(ctx, text, Some(span))
}

/// Branches on `value` being null, merging what each arm lowers into one `result_type` value.
fn branch_on_null(
    ctx: &mut LoweringContext<'_, '_>,
    value: LoweredValue,
    result_type: &PhpType,
    span: Span,
    null_arm: impl FnOnce(&mut LoweringContext<'_, '_>) -> LoweredValue,
    value_arm: impl FnOnce(&mut LoweringContext<'_, '_>) -> LoweredValue,
) -> LoweredValue {
    let is_null = ctx.emit_value(
        Op::IsNull,
        vec![value.value],
        None,
        PhpType::Bool,
        Op::IsNull.default_effects(),
        Some(span),
    );
    let temp_name = ctx.declare_owned_hidden_temp(result_type.clone());
    let before = ctx.initialized_slots_snapshot();
    let null_block = ctx.builder.create_named_block("builtin_null.null", Vec::new());
    let value_block = ctx.builder.create_named_block("builtin_null.value", Vec::new());
    let merge_block = ctx.builder.create_named_block("builtin_null.merge", Vec::new());
    ctx.builder.terminate(Terminator::CondBr {
        cond: is_null.value,
        then_target: null_block,
        then_args: Vec::new(),
        else_target: value_block,
        else_args: Vec::new(),
    });

    ctx.builder.position_at_end(null_block);
    ctx.restore_initialized_slots(before.clone());
    let result = null_arm(ctx);
    store_value_into_temp(ctx, &temp_name, result_type.clone(), result, span);
    let after_null = ctx.initialized_slots_snapshot();
    branch_to(ctx, merge_block);

    ctx.builder.position_at_end(value_block);
    ctx.restore_initialized_slots(before.clone());
    let result = value_arm(ctx);
    store_value_into_temp(ctx, &temp_name, result_type.clone(), result, span);
    let after_value = ctx.initialized_slots_snapshot();
    branch_to(ctx, merge_block);

    ctx.builder.position_at_end(merge_block);
    ctx.restore_initialized_slots(merge_initialized_slots_for_expr(
        &before, after_null, true, after_value, true,
    ));
    take_owned_temp(ctx, &temp_name, span)
}

/// Whether the backend of this builtin cannot take a null operand at `index` as such.
fn needs_replacement(name: &str, index: usize, count: usize) -> bool {
    match name {
        "umask" | "strtotime" | "localtime" | "fgets" | "fwrite" | "fputs" => index + 1 == count,
        _ => false,
    }
}

/// Builds the operand list meaning "operand `index` is null": the argument omitted where the
/// backend only knows that spelling, and a literal `null` everywhere else.
fn null_operands(
    ctx: &mut LoweringContext<'_, '_>,
    operands: &[crate::ir::ValueId],
    index: usize,
    name: &str,
    span: Span,
) -> Vec<crate::ir::ValueId> {
    let mut call = operands.to_vec();
    if needs_replacement(name, index, operands.len()) {
        call.truncate(index);
    } else {
        call[index] = ctx
            .emit_value(
                Op::ConstNull,
                Vec::new(),
                None,
                PhpType::Void,
                Op::ConstNull.default_effects(),
                Some(span),
            )
            .value;
    }
    call
}

/// Runs the builtin's own lowering hook.
fn lower_call(
    ctx: &mut LoweringContext<'_, '_>,
    def: &'static crate::builtins::registry::BuiltinDef,
    operands: &[crate::ir::ValueId],
    php_type: &PhpType,
    span: Span,
) -> LoweredBuiltinValue {
    crate::builtins::semantics::lower_registry_call(ctx, def, operands, php_type, span)
        .unwrap_or_else(|error| {
            panic!(
                "checked builtin {} failed backend-neutral EIR lowering at {}:{}: {}",
                def.name, span.line, span.col, error,
            )
        })
}
