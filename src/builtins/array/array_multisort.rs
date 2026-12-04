//! Purpose:
//! Home of the PHP `array_multisort` builtin: its single-source registry declaration and semantic target.
//!
//! Called from:
//! - Checker, EIR, optimizer, ownership, and callable consumers through `crate::builtins::registry`.
//!
//! Key details:
//! - The contract is php's `array_multisort(&$array, &...$rest)`: a by-reference first array and a
//!   by-reference tail. The `ref` markers are mandatory for in-place mutation.
//! - The name resolver rewrites every call except exactly two arguments that both name storage to
//!   `__elephc_array_multisort` (`crate::array_gradual_prelude`), which takes any number of arrays
//!   and sort flags. Only the two-variable form reaches this builtin and its native helper.
//! - `check` accepts concrete indexed arrays, dynamic Mixed cells and declared PHP arrays.
//!   The backend validates that boxed values still use indexed storage.

use crate::builtins::spec::BuiltinCheckCtx;
use crate::errors::CompileError;
use crate::types::PhpType;

builtin! {
    contract: "array_multisort",
    check: check,
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ArrayMultisort,
    ),
}

/// Validates argument types for an `array_multisort` call.
///
/// Accepts concrete indexed arrays, dynamic Mixed cells or declared PHP arrays for every argument.
/// Returns `Ok(PhpType::Bool)` on success.
fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    for index in 0..cx.args.len() {
        let ty = cx.checker.infer_type(&cx.args[index], cx.env)?;
        if !matches!(&ty, PhpType::Array(_) | PhpType::Mixed) && !ty.is_php_array() {
            return Err(CompileError::new(cx.span, "array_multisort() arguments must be indexed arrays"));
        }
    }
    Ok(PhpType::Bool)
}
