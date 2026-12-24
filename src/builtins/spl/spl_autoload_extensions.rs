//! Purpose:
//! Home of the PHP `spl_autoload_extensions` builtin: its single-source registry declaration and semantic target.
//!
//! Called from:
//! - Checker, EIR, optimizer, ownership, and callable consumers through `crate::builtins::registry`.
//!
//! Key details:
//! - A run-time argument is bound to `?string` by `crate::runtime_value_builtin_prelude`.
//! - Returns the current extension string (`Str`) in all cases.

use crate::builtins::spec::BuiltinCheckCtx;
use crate::errors::CompileError;
use crate::types::PhpType;

builtin! {
    contract: "spl_autoload_extensions",
    check: check,
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::SplAutoloadExtensions,
    ),
}

/// Returns `Str`; an argument that is not a literal takes the run-time helper.
fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    if let Some(arg) = cx.args.first() {
        cx.checker.infer_type(arg, cx.env)?;
    }
    Ok(PhpType::Str)
}
