//! Purpose:
//! Home of the internal `__elephc_date_default_timezone_set` builtin: the zone switch the
//! compiler's own declarations make and undo around a date computation.
//!
//! Called from:
//! - The injected DateTime, DateTimeZone and OPcache declarations.
//!
//! Key details:
//! - `internal: true`: never PHP-visible, so `function_exists()` does not report it.
//! - Unlike `date_default_timezone_set()`, it does not record that the program chose a zone,
//!   so a later `ini_set('date.timezone', …)` still applies.

builtin! {
    contract: "__elephc_date_default_timezone_set",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcDateDefaultTimezoneSet,
    ),
}
