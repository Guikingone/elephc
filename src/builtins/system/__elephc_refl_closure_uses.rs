//! Purpose:
//! Declares the internal builtin `__elephc_refl_closure_uses`: the variables a closure captured.
//!
//! Called from:
//! - The synthesized `ReflectionFunction::getClosureUsedVariables()` and `getStaticVariables()`.
//!
//! Key details:
//! - Reads the descriptor of a boxed callable; a value that is not a closure answers `[]`.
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
    contract: "__elephc_refl_closure_uses",
    check: check,
    semantics: internal_eir_semantics(
        lower,
        Effects::READS_GLOBAL.union(Effects::READS_HEAP).union(Effects::ALLOC_HEAP)
            .union(Effects::REFCOUNT_OP),
        BuiltinResultOwnership::Fresh,
    ),
}

/// `array<string, mixed>`, the type of the list.
fn used_variables_type() -> PhpType {
    PhpType::AssocArray {
        key: Box::new(PhpType::Str),
        value: Box::new(PhpType::Mixed),
    }
}

/// Checks the operand and types the result.
fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    for arg in cx.args.iter() {
        cx.checker.infer_type(arg, cx.env)?;
    }
    Ok(used_variables_type())
}

/// Lowers the call to its dedicated EIR primitive.
fn lower(
    ctx: &mut dyn BuiltinLoweringContext,
    call: &NormalizedBuiltinCall<'_>,
) -> Result<LoweredBuiltinValue, crate::builtins::semantics::BuiltinLoweringError> {
    Ok(ctx.emit_value(
        Op::ReflClosureUses,
        vec![call.operand(0)?],
        None,
        used_variables_type(),
        Op::ReflClosureUses.default_effects(),
        Some(call.span),
    ))
}
