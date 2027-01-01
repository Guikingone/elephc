//! Purpose:
//! Home of the PHP `phpinfo` builtin: its declaration and backend-neutral EIR lowering.
//!
//! Called from:
//! - Checker, EIR, optimizer, ownership, and callable consumers through
//!   `crate::builtins::registry`.
//!
//! Key details:
//! - The page is printed by the injected `crate::phpinfo_prelude` functions, which read the
//!   configuration, environment and variables when the call runs; the lowering only calls them.

use crate::builtins::semantics::{
    BuiltinCallablePolicy, BuiltinEffects, BuiltinLowering, BuiltinLoweringContext,
    BuiltinLoweringError, BuiltinRequirements, BuiltinResultOwnership, BuiltinResultType,
    BuiltinRuntimeFunctions, BuiltinSemantics, BuiltinTargetStrategy, BuiltinTargetSupport,
    BuiltinValidation, LoweredBuiltinValue, NormalizedBuiltinCall,
};
use crate::ir::{Immediate, Op};
use crate::types::PhpType;

/// `INFO_ALL`, the default of `$flags`.
const INFO_ALL: i64 = 4_294_967_295;

builtin! {
    contract: "phpinfo",
    semantics: BuiltinSemantics {
        validation: BuiltinValidation::SignatureOnly,
        result_type: BuiltinResultType::Declared,
        effects: BuiltinEffects::Static(crate::ir::Effects::all()),
        result_ownership: BuiltinResultOwnership::NonHeap,
        requirements: BuiltinRequirements::Static(&[]),
        target_strategy: BuiltinTargetStrategy::EirGraph,
        target_support: BuiltinTargetSupport::All,
        runtime_functions: BuiltinRuntimeFunctions::None,
        argument_lowering: crate::builtins::semantics::BuiltinArgumentLowering::Standard,
        callable: BuiltinCallablePolicy::StaticOnly("phpinfo() accepts no callback"),
        lowering: BuiltinLowering::Eir(lower),
    },
}

/// Calls the injected page printer with the flags and returns its boolean.
fn lower(
    ctx: &mut dyn BuiltinLoweringContext,
    call: &NormalizedBuiltinCall<'_>,
) -> Result<LoweredBuiltinValue, BuiltinLoweringError> {
    let flags = call.operands.first().copied().unwrap_or_else(|| {
        ctx.emit_value(
            Op::ConstI64,
            Vec::new(),
            Some(Immediate::I64(INFO_ALL)),
            PhpType::Int,
            Op::ConstI64.default_effects(),
            Some(call.span),
        )
        .value
    });
    Ok(ctx.emit_user_call(crate::phpinfo_prelude::ENTRY, vec![flags], PhpType::Bool, Some(call.span)))
}
