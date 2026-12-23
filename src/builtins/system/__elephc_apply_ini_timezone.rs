//! Purpose:
//! Home of the internal `__elephc_apply_ini_timezone` builtin: installs the zone named by the
//! `date.timezone` directive as the default zone.
//!
//! Called from:
//! - The injected `ini_set()` / `ini_restore()` wrappers.
//!
//! Key details:
//! - `internal: true`: never PHP-visible, so `function_exists()` does not report it.
//! - A zone chosen by `date_default_timezone_set()` outranks the directive and is kept.

builtin! {
    contract: "__elephc_apply_ini_timezone",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcApplyIniTimezone,
    ),
}
