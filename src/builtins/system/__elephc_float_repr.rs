//! Purpose:
//! Home of the internal `__elephc_float_repr` builtin: renders a float with `var_dump`'s formatter, for the `var_export` prelude.
//!
//! Called from:
//! - The injected `ini_set()` / `ini_restore()` wrappers or the `var_export` prelude.
//!
//! Key details:
//! - `internal: true`: never PHP-visible, so `function_exists()` does not report it.
//! - Its effects name the global precision cell, so the optimizer never folds two calls together
//!   or moves one across an `ini_set()`.

builtin! {
    contract: "__elephc_float_repr",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcFloatRepr,
    ),
}
