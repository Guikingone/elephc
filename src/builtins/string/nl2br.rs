//! Purpose:
//! Home of the PHP `nl2br` builtin and its backend-neutral runtime semantics.
//!
//! Called from:
//! - The builtin registry, checker, optimizer, and AST-to-EIR builtin lowering path.
//!
//! Key details:
//! - `$use_xhtml` chooses between `<br />` and `<br>`; the backend passes php's default (`true`)
//!   when the call leaves it out.
//! - Concrete helper symbols and registers are selected only by the target backend.

builtin! {
    contract: "nl2br",
    semantics: semantics(),
}

/// A string can select `nl2br` at run time (`$function($value)`, `array_map('nl2br', $lines)`).
const fn semantics() -> crate::builtins::semantics::BuiltinSemantics {
    let mut semantics =
        crate::builtins::semantics::runtime_fn_semantics(crate::ir::RuntimeFnId::Nl2br);
    semantics.callable = crate::builtins::semantics::BuiltinCallablePolicy::Dynamic(
        crate::builtins::semantics::callable_accepts_string_source,
    );
    semantics
}
