//! Purpose:
//! Binds the internal `__elephc_fprintf_values` alias: `fprintf($stream, ...$values)` over an array.
//!
//! Called from:
//! - The `sprintf`/`printf`/`fprintf` spread rewrite in `crate::ir_lower::expr::function_calls`.
//!
//! Key details:
//! - Lowers like `vfprintf` but formats with the error contract of the function the program wrote
//!   (`ArgumentCountError` for a missing argument, not the `v*printf()` `ValueError`).

use crate::builtins::spec::BuiltinCheckCtx;
use crate::errors::CompileError;
use crate::types::PhpType;

builtin! {
    contract: "__elephc_fprintf_values",
    check: check,
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::FprintfValues,
    ),
}

/// Validates the stream argument is a stream resource and returns `Int`.
fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    crate::types::checker::builtins::io::common::ensure_stream_resource(
        cx.checker,
        cx.name,
        &cx.args[0],
        cx.env,
    )?;
    Ok(PhpType::Int)
}
