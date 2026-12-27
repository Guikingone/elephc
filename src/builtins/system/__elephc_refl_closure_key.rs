//! Purpose:
//! Declares the internal builtin `__elephc_refl_closure_key`: the compiled symbol of the closure
//! literal a callable was made from.
//!
//! Called from:
//! - The synthesized `ReflectionFunction` constructor, to find the row of one closure literal.
//!
//! Key details:
//! - Closures written on one line share their PHP name, and only the symbol tells them apart.
//! - A callable that is no compiled closure literal answers "".
//! - `internal: true` keeps this compiler primitive out of PHP-visible builtin catalogs.

use crate::builtins::semantics::{
    internal_eir_semantics, BuiltinLoweringContext, BuiltinResultOwnership,
    LoweredBuiltinValue, NormalizedBuiltinCall,
};
use crate::builtins::spec::BuiltinCheckCtx;
use crate::errors::CompileError;
use crate::ir::{Effects, Op};
use crate::types::PhpType;

builtin! {
    contract: "__elephc_refl_closure_key",
    check: check,
    semantics: internal_eir_semantics(
        lower,
        Effects::READS_GLOBAL,
        BuiltinResultOwnership::Borrowed,
    ),
}

/// Checks the operand and types the result.
fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    for arg in cx.args.iter() {
        cx.checker.infer_type(arg, cx.env)?;
    }
    Ok(PhpType::Str)
}

/// Lowers the call to its dedicated EIR primitive.
fn lower(
    ctx: &mut dyn BuiltinLoweringContext,
    call: &NormalizedBuiltinCall<'_>,
) -> Result<LoweredBuiltinValue, crate::builtins::semantics::BuiltinLoweringError> {
    Ok(ctx.emit_value(
        Op::ReflClosureKey,
        vec![call.operand(0)?],
        None,
        PhpType::Str,
        Op::ReflClosureKey.default_effects(),
        Some(call.span),
    ))
}
