//! Purpose:
//! Home of the PHP `get_loaded_extensions` builtin: its single-source registry declaration and
//! semantic target.
//!
//! Called from:
//! - Checker, EIR, optimizer, ownership, and callable consumers through `crate::builtins::registry`.
//!
//! Key details:
//! - `check` narrows the declared `Mixed` return to `Array<Str>`: a literal `$zend_extensions`
//!   flag picks the list at compile time, a dynamic one picks between the two baked lists.
//! - The regular and Zend extension lists are resolved at codegen against compile-time-known sets.

use crate::builtins::spec::BuiltinCheckCtx;
use crate::errors::CompileError;
use crate::types::PhpType;

builtin! {
    contract: "get_loaded_extensions",
    check: check,
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::GetLoadedExtensions,
    ),
}

/// Narrows the return type to `Array<Str>`.
///
/// Both candidate lists of extension names are known at compile time: a literal flag selects one
/// during lowering, a bool/int expression selects at run time, and any other value takes the
/// run-time helper.
fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    if let Some(flag) = cx.args.first() {
        cx.checker.infer_type(flag, cx.env)?;
    }
    Ok(PhpType::Array(Box::new(PhpType::Str)))
}
