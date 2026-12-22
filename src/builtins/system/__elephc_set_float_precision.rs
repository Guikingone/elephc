//! Purpose:
//! Home of the internal `__elephc_set_float_precision` builtin: installs the live `precision`
//! value the float-to-string conversions read.
//!
//! Called from:
//! - The injected `ini_set('precision', …)` / `ini_restore('precision')` wrappers after the Core
//!   INI engine has accepted the new value.
//!
//! Key details:
//! - `internal: true`: never PHP-visible, so `function_exists()` does not report it.
//! - The lowering writes `_rt_precision` and the shared `%.<n>G` format text, so it carries
//!   `WRITES_GLOBAL`; the optimizer must never fold two calls together or drop one.

builtin! {
    contract: "__elephc_set_float_precision",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcSetFloatPrecision,
    ),
}
