//! Purpose:
//! Binds the internal `__elephc_printf_values` alias: `printf(...$values)` over an array.
//!
//! Called from:
//! - The `sprintf`/`printf`/`fprintf` spread rewrite in `crate::ir_lower::expr::function_calls`.
//!
//! Key details:
//! - Lowers like `vprintf` but formats with the error contract of the function the program wrote
//!   (`ArgumentCountError` for a missing argument, not the `v*printf()` `ValueError`).

builtin! {
    contract: "__elephc_printf_values",
    semantics: crate::builtins::semantics::with_argument_lowering(
        crate::builtins::semantics::runtime_fn_semantics(
            crate::ir::RuntimeFnId::PrintfValues,
        ),
        crate::builtins::semantics::BuiltinArgumentLowering::BareArrayValues {
            arg: 1,
            sole: false,
        },
    ),
}
