//! Purpose:
//! Home of the internal `__elephc_strtotime_error` builtin: its declaration and semantic metadata.
//!
//! Called from:
//! - Checker, EIR, optimizer, ownership, and callable consumers through
//!   `crate::builtins::registry`.
//!
//! Key details:
//! - Internal (`internal: true`), used by the synthetic `DateTime` constructor and `date_create`.
//! - Returns php's exact `Failed to parse time string (...) at position N (c): message` text for the
//!   first parse error of a date string, or `""` when the string parses.

builtin! {
    contract: "__elephc_strtotime_error",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcStrtotimeError,
    ),
}
