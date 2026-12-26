//! Purpose:
//! Home of the internal `__elephc_lazy_op` builtin: the slot and header
//! primitives behind php 8.4 lazy objects.
//!
//! Called from:
//! - The injected lazy-object prelude (`src/lazy_object_prelude.rs`).
//!
//! Key details:
//! - `internal: true`: never PHP-visible.
//! - Lowers to `__rt_lazy_op` (`crate::codegen_support::runtime::objects`); a non-object value
//!   answers zero.

builtin! {
    contract: "__elephc_lazy_op",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcLazyOp,
    ),
}
