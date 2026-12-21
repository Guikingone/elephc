//! Purpose:
//! Home of the PHP `header_register_callback` builtin: its declaration and semantic metadata.
//!
//! Called from:
//! - `crate::builtins::system` during builtin inventory collection.
//!
//! Key details:
//! - A direct call is intercepted during EIR lowering (`ir_lower::expr::tick_functions`), which
//!   normalizes the callback and builds its argument container exactly as for
//!   `register_shutdown_function()`.
//! - The runtime slot holds ONE callback, which fires once, right before the first response byte
//!   leaves the output-buffering stack or, when the script printed nothing, after the final
//!   output drain. The callback can still call `header()` and `header_remove()`.
//! - The function is direct-only: a run-time function name or first-class callable for it has
//!   no wrapper that could build that container.

builtin! {
    contract: "header_register_callback",
    semantics: crate::builtins::system::core_support::core_builtin_direct_only_semantics(
        crate::ir::CoreBuiltinOp::HeaderRegisterCallback,
        lower,
        "header_register_callback() cannot be called through a run-time function name or a first-class callable",
    ),
}

/// Lowers this PHP Core builtin through its typed EIR selector.
fn lower(
    ctx: &mut dyn crate::builtins::semantics::BuiltinLoweringContext,
    call: &crate::builtins::semantics::NormalizedBuiltinCall<'_>,
) -> Result<
    crate::builtins::semantics::LoweredBuiltinValue,
    crate::builtins::semantics::BuiltinLoweringError,
> {
    crate::builtins::system::core_support::lower_core_builtin(
        ctx,
        call,
        crate::ir::CoreBuiltinOp::HeaderRegisterCallback,
    )
}
