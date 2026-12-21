//! Purpose:
//! Shares array validation and boxed result typing for comparator-based set operations.
//!
//! Called from:
//! - The builtin bindings of `array_udiff`, `array_uintersect` and their eight key-aware
//!   relatives, from `array_diff_ukey` to `array_uintersect_uassoc`.
//!
//! Key details:
//! - Infers input element contexts before checking an unannotated comparator.
//! - A value comparator is checked against the two element types; a key comparator against
//!   two `mixed` keys, because an array key is an int or a string.
//! - Direct and callable paths return the same key-preserving boxed PHP array.
//! - `array_change_key_case` reuses `semantics` for the same boxed keyed result.

use crate::builtins::semantics::{BuiltinResultType, BuiltinSemanticInput, BuiltinSemantics};
use crate::builtins::spec::BuiltinCheckCtx;
use crate::errors::CompileError;
use crate::types::PhpType;

/// Gives static and dynamic callers an authoritative boxed result representation.
pub(super) const fn semantics(target: crate::ir::RuntimeFnId) -> BuiltinSemantics {
    let mut semantics = crate::builtins::semantics::runtime_fn_semantics(target);
    semantics.result_type = BuiltinResultType::Shared(result_type);
    semantics
}

/// Set selection may leave integer holes or string keys, regardless of input layout.
fn result_type(_input: &BuiltinSemanticInput<'_>) -> PhpType {
    PhpType::php_array()
}

/// Returns how many trailing comparators the function takes, and whether the first of them is a
/// value comparator (the `u`-prefixed value family) rather than a key comparator.
pub(crate) fn comparator_shape(name: &str) -> (usize, bool, bool) {
    match crate::names::php_symbol_key(name.trim_start_matches('\\')).as_str() {
        "array_diff_ukey" | "array_intersect_ukey" | "array_diff_uassoc"
        | "array_intersect_uassoc" => (1, false, true),
        "array_udiff_uassoc" | "array_uintersect_uassoc" => (2, true, true),
        _ => (1, true, false),
    }
}

/// Validates every array operand and contextualizes each comparator's two inputs.
///
/// php takes any number of arrays followed by one comparator (two for the `u*_uassoc` forms); the
/// lowering folds the extra arrays into nested two-array calls (`lower_variadic_array_replace`).
pub(super) fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    let (comparators, has_value, has_key) = comparator_shape(cx.name);
    // The contract's `min_args` (2, or 3 for the `u*_uassoc` forms) rejects a shorter call first.
    let array_count = cx.args.len().saturating_sub(comparators);
    let mut types = Vec::with_capacity(array_count);
    for (index, argument) in cx.args.iter().take(array_count).enumerate() {
        let array = cx.checker.infer_type(argument, cx.env)?;
        if !matches!(array.codegen_repr(),
            PhpType::Array(_) | PhpType::AssocArray { .. } | PhpType::Mixed | PhpType::Union(_))
        {
            return Err(CompileError::new(argument.span, &format!(
                "{}(): Argument #{} must be of type array, {} given",
                cx.name, index + 1, crate::types::diagnostic_names::php_type_name(&array))));
        }
        types.push(crate::types::checker::builtins::array_element_type(&array));
    }
    if array_count < 2 {
        return Err(CompileError::new(cx.span, &format!(
            "{}(): Argument #2 must be a valid callback, array callback must have exactly two members",
            cx.name)));
    }
    let value_comparator = has_value.then(|| array_count);
    let key_comparator = has_key.then(|| cx.args.len().saturating_sub(1));
    if let Some(callback) = value_comparator.and_then(|position| cx.args.get(position)) {
        // The value comparator always receives two elements, whatever the number of arrays: the
        // shared element type when the arrays agree on one, `mixed` otherwise.
        let element = if types.iter().all(|ty| *ty == types[0]) { types[0].clone() } else { PhpType::Mixed };
        crate::types::checker::builtins::check_array_callback_builtin_call(
            cx.checker, callback, &[element.clone(), element], cx.span, cx.env,
            &format!("{}() comparator", cx.name),
        )?;
    }
    if let Some(callback) = key_comparator.and_then(|position| cx.args.get(position)) {
        crate::types::checker::builtins::check_array_callback_builtin_call(
            cx.checker, callback, &[PhpType::Mixed, PhpType::Mixed], cx.span, cx.env,
            &format!("{}() key comparator", cx.name),
        )?;
    }
    Ok(PhpType::php_array())
}
