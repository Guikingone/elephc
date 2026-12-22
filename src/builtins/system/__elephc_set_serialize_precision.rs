//! Purpose:
//! Home of the internal `__elephc_set_serialize_precision` builtin: installs the live `serialize_precision` value the float serializers read.
//!
//! Called from:
//! - The injected `ini_set()` / `ini_restore()` wrappers or the `var_export` prelude.
//!
//! Key details:
//! - `internal: true`: never PHP-visible, so `function_exists()` does not report it.
//! - Its effects name the global precision cell, so the optimizer never folds two calls together
//!   or moves one across an `ini_set()`.

builtin! {
    contract: "__elephc_set_serialize_precision",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcSetSerializePrecision,
    ),
}
