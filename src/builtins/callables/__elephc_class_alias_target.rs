//! Purpose:
//! Home of the internal `__elephc_class_alias_target` builtin: maps a class-name string through
//! the run-time `class_alias()` table to the name of the compiled class.
//!
//! Called from:
//! - `crate::ir_lower::expr::class_introspection`, before it compares a run-time class name with
//!   the compiled class names.
//!
//! Key details:
//! - `internal: true`: never PHP-visible; lowering emits the runtime call directly.
//! - A name that is no alias answers itself. The result is always a string of its own.

builtin! {
    contract: "__elephc_class_alias_target",
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ElephcClassAliasTarget,
    ),
}
