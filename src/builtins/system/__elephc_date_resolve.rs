//! Purpose:
//! Home of the internal `__elephc_date_resolve` builtin: its declaration and semantic metadata.
//!
//! Called from:
//! - Checker, EIR, optimizer, ownership, and callable consumers through
//!   `crate::builtins::registry`.
//!
//! Key details:
//! - Internal (`internal: true`), used by the synthetic `DateTime` constructor and `modify()`.
//! - Takes one request record and returns one answer record (see `elephc_tz::timelib::object`).

builtin! {
    contract: "__elephc_date_resolve",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcDateResolve,
    ),
}
