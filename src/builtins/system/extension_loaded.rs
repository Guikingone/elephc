//! Purpose:
//! Home of the PHP `extension_loaded` builtin: its single-source registry declaration and
//! semantic target.
//!
//! Called from:
//! - Checker, EIR, optimizer, ownership, and callable consumers through `crate::builtins::registry`.
//!
//! Key details:
//! - A literal name const-folds at codegen, a dynamic one lowers to a baked case-insensitive
//!   membership test. The *set* of extensions is always statically known (AOT link set).
//! - Membership is resolved at codegen against a compile-time-known extension set; there is no
//!   runtime state in this increment.

use crate::builtins::spec::BuiltinCheckCtx;
use crate::errors::CompileError;
use crate::types::PhpType;

builtin! {
    contract: "extension_loaded",
    check: check,
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ExtensionLoaded,
    ),
}

/// Returns `bool`.
///
/// AOT compilation knows the full set of loaded extensions, so only the NAME is read at run time:
/// a literal const-folds, a `string` expression lowers to a baked case-insensitive membership
/// test, and any other value is bound to `string` by the run-time helper.
fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    cx.checker.infer_type(&cx.args[0], cx.env)?;
    Ok(PhpType::Bool)
}
