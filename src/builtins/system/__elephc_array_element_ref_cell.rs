//! Purpose:
//! Internal probe `__elephc_array_element_ref_cell`: whether one array element is a PHP reference
//! that something besides the array still holds, and which cell it is.
//!
//! Called from:
//! - The synthesized body of `ReflectionReference::fromArrayElement()`.
//!
//! Key details:
//! - Answers `-1` for an absent key, `0` for a plain or ignorable (single-owner) element, and the
//!   reference cell address otherwise; the result is a plain integer.
//! - Read-only: the runtime probe borrows both operands and never allocates or throws.

builtin! {
    contract: "__elephc_array_element_ref_cell",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcArrayElementRefCell,
    ),
}
