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

/// Returns how many trailing arguments are comparators, and whether the value comparator and the
/// key comparator are among them: `(value, key)` are counted back from the last argument, because
/// php accepts any number of arrays before the comparators.
fn comparator_slots(name: &str) -> (bool, bool) {
    match crate::names::php_symbol_key(name.trim_start_matches('\\')).as_str() {
        "array_diff_ukey" | "array_intersect_ukey" | "array_diff_uassoc"
        | "array_intersect_uassoc" => (false, true),
        "array_udiff_uassoc" | "array_uintersect_uassoc" => (true, true),
        _ => (true, false),
    }
}

/// Validates both array operands and contextualizes each comparator's two inputs.
pub(super) fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    // php accepts any number of arrays before the comparator; the lowering folds the extra arrays
    // into nested two-array calls (`lower_variadic_array_replace`), so every array operand is
    // validated here and the last argument is the comparator.
    let (has_value, has_key) = comparator_slots(cx.name);
    let comparators = usize::from(has_value) + usize::from(has_key);
    if cx.args.len() < 2 + comparators {
        return Err(CompileError::new(cx.span,
            &format!("{}() needs at least two arrays and a comparator", cx.name)));
    }
    let array_count = cx.args.len() - comparators;
    let mut types = Vec::with_capacity(array_count);
    for (index, argument) in cx.args.iter().take(array_count).enumerate() {
        let array = cx.checker.infer_type(argument, cx.env)?;
        if !matches!(array.codegen_repr(),
            PhpType::Array(_) | PhpType::AssocArray { .. } | PhpType::Mixed | PhpType::Union(_))
        {
            return Err(CompileError::new(argument.span,
                &format!("{}() argument #{} must be array", cx.name, index + 1)));
        }
        types.push(crate::types::checker::builtins::array_element_type(&array));
    }
    if has_value {
        let callback = &cx.args[array_count];
        // The value comparator always receives two elements, whatever the number of arrays: the
        // shared element type when the arrays agree on one, `mixed` otherwise.
        let element = if types.iter().all(|ty| *ty == types[0]) { types[0].clone() } else { PhpType::Mixed };
        crate::types::checker::builtins::check_array_callback_builtin_call(
            cx.checker, callback, &[element.clone(), element], cx.span, cx.env,
            &format!("{}() comparator", cx.name),
        )?;
    }
    if has_key {
        let callback = &cx.args[cx.args.len() - 1];
        crate::types::checker::builtins::check_array_callback_builtin_call(
            cx.checker, callback, &[PhpType::Mixed, PhpType::Mixed], cx.span, cx.env,
            &format!("{}() key comparator", cx.name),
        )?;
    }
    Ok(PhpType::php_array())
}
