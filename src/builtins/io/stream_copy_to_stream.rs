//! Purpose:
//! Home of the PHP `stream_copy_to_stream` builtin: its single-source registry declaration and semantic target.
//!
//! Called from:
//! - Checker, EIR, optimizer, ownership, and callable consumers through `crate::builtins::registry`.
//!
//! Key details:
//! - `check` validates both stream resource arguments, then validates `length` (int|null) and
//!   `offset` (int) via `stream_support` helpers. Returns `Union(Int, Bool)`.
//! - `length` and `offset` are optional with defaults `null` and `-1` respectively.
//! - `returns: Mixed` is used because the union cannot be expressed through the scalar field.

use crate::builtins::spec::BuiltinCheckCtx;
use crate::builtins::io::stream_support;
use crate::errors::CompileError;
use crate::types::PhpType;
use crate::types::checker::builtins::io::common;

builtin! {
    contract: "stream_copy_to_stream",
    check: check,
    semantics: semantics(),
}

/// Keeps a nullable `$length` unconverted: a null held in a boxed value means no limit, which a
/// cast to `int` at the call would turn into a limit of zero bytes.
const fn semantics() -> crate::builtins::semantics::BuiltinSemantics {
    let mut semantics =
        crate::builtins::semantics::runtime_fn_semantics(crate::ir::RuntimeFnId::StreamCopyToStream);
    semantics.argument_lowering =
        crate::builtins::semantics::BuiltinArgumentLowering::PreserveNullable;
    semantics
}

/// Validates both stream resource arguments, optional length (int|null), and optional offset (int).
/// Returns `Union(Int, Bool)` reflecting PHP's false-on-failure return.
fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    common::ensure_stream_resource(cx.checker, cx.name, &cx.args[0], cx.env)?;
    common::ensure_stream_resource(cx.checker, cx.name, &cx.args[1], cx.env)?;
    if let Some(length) = cx.args.get(2) {
        stream_support::ensure_optional_int(cx.checker, cx.name, "length", length, cx.env)?;
    }
    if let Some(offset) = cx.args.get(3) {
        stream_support::ensure_int(cx.checker, cx.name, "offset", offset, cx.env)?;
    }
    Ok(cx.checker.normalize_union_type(vec![PhpType::Int, PhpType::False]))
}
