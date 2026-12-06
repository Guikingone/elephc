//! Purpose:
//! Declares the internal builtin `__elephc_refl_closure_capture`: one fact about a closure's
//! captured variables (their count, a name, a value).
//!
//! Called from:
//! - The synthesized `ReflectionFunction::getClosureUsedVariables()` and `getStaticVariables()`
//!   of a table-built reflector.
//!
//! Key details:
//! - Operand 1 is the capture index, operand 2 the fact: 0 the capture count, 1 the name of
//!   capture `index`, 2 its current value. A descriptor that is no closure, or an index past the
//!   end, answers 0 for the count and null otherwise.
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
    contract: "__elephc_refl_closure_capture",
    check: check,
    semantics: internal_eir_semantics(
        lower,
        Effects::READS_GLOBAL.union(Effects::READS_HEAP).union(Effects::ALLOC_HEAP),
        BuiltinResultOwnership::Fresh,
    ),
}

/// Checks the operands and types the result.
fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    for arg in cx.args.iter() {
        cx.checker.infer_type(arg, cx.env)?;
    }
    Ok(PhpType::Mixed)
}

/// Lowers the call to its dedicated EIR primitive.
fn lower(
    ctx: &mut dyn BuiltinLoweringContext,
    call: &NormalizedBuiltinCall<'_>,
) -> Result<LoweredBuiltinValue, crate::builtins::semantics::BuiltinLoweringError> {
    Ok(ctx.emit_value(
        Op::ReflClosureCapture,
        vec![call.operand(0)?, call.operand(1)?, call.operand(2)?],
        None,
        PhpType::Mixed,
        Op::ReflClosureCapture.default_effects(),
        Some(call.span),
    ))
}
