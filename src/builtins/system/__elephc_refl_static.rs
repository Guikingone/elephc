//! Purpose:
//! Declares the internal builtin `__elephc_refl_static`: one fact about one row of the table of
//! function and method `static` variables the compiler emits (`_refl_statics`).
//!
//! Called from:
//! - The synthesized `ReflectionFunction::getStaticVariables()` and
//!   `ReflectionMethod::getStaticVariables()` of a table-built reflector.
//!
//! Key details:
//! - Operand 1 is the row index, operand 2 the fact: 0 the row count, 1 the function name
//!   (`g`, `Class::method`), 2 the variable name, 3 whether the static is initialised (int 0/1),
//!   4 its current value. An index past the end answers null.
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
    contract: "__elephc_refl_static",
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
        Op::ReflStaticLocal,
        vec![call.operand(0)?, call.operand(1)?],
        None,
        PhpType::Mixed,
        Op::ReflStaticLocal.default_effects(),
        Some(call.span),
    ))
}
