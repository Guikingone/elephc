//! Purpose:
//! Home of the internal `__elephc_lazy_key` builtin: the mangled name of an
//! object's Nth declared property row.
//!
//! Called from:
//! - The injected lazy-object prelude (`src/lazy_object_prelude.rs`).
//!
//! Key details:
//! - `internal: true`: never PHP-visible.
//! - Lowers to `__rt_lazy_key` (`crate::codegen_support::runtime::objects`); a non-object value
//!   answers the empty string.

builtin! {
    contract: "__elephc_lazy_key",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcLazyKey,
    ),
}
