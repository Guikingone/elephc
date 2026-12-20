//! Purpose:
//! Home of the internal `__elephc_ini_pcre_sync` builtin: mirrors a changed `pcre.*` directive
//! into the PCRE2 shim for the injected `ini_set()`, `ini_alter()` and `ini_restore()` wrappers.
//!
//! Called from:
//! - The shared ini prelude (`crate::shared_ini_prelude`).
//!
//! Key details:
//! - `internal: true`: never PHP-visible, so `function_exists()` does not report it.
//! - The store (`__elephc_shared_ini`) owns the raw directive text; this call only hands the shim
//!   the new "name=value" so matching honours it. A program without regex has no shim, and the
//!   call lowers to nothing.

builtin! {
    contract: "__elephc_ini_pcre_sync",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcIniPcreSync,
    ),
}
