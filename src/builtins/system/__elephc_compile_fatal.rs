//! Purpose:
//! Home of the internal `__elephc_compile_fatal` builtin: php's uncatchable compile fatal, for a
//! construct the compiler refuses in code php would only compile when it runs.
//!
//! Called from:
//! - `crate::literal_eval_inline`, where an inlined literal `eval` declares a name twice.
//!
//! Key details:
//! - The message is the complete diagnostic line (`"Fatal error: ...\n"`); it is displayed as
//!   `display_errors` says and the process exits with status 255, so no `catch` sees it.

builtin! {
    contract: "__elephc_compile_fatal",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcCompileFatal,
    ),
}
