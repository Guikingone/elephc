//! Purpose:
//! Home of the PHP `substr_replace` builtin: its declaration and semantic metadata.
//!
//! Called from:
//! - Checker, EIR, optimizer, ownership, and callable consumers through
//!   `crate::builtins::registry`.
//!
//! Key details:
//! - Accepts required `string`, `replace`, and `offset` params, plus an optional
//!   `length` param defaulting to null.
//! - A call over an array operand is routed to `crate::array_string_builtin_prelude`.

use crate::builtins::semantics::{
    runtime_fn_semantics, BuiltinResultType, BuiltinSemanticInput, BuiltinSemantics,
};
use crate::types::PhpType;


builtin! {
    contract: "substr_replace",
    semantics: substr_replace_semantics(),
}

/// Builds runtime semantics whose result follows php's subject-shaped return type.
const fn substr_replace_semantics() -> BuiltinSemantics {
    let mut semantics = runtime_fn_semantics(crate::ir::RuntimeFnId::SubstrReplace);
    semantics.result_type = BuiltinResultType::Shared(substr_replace_result_type);
    semantics
}

/// php answers an array for an array `$string`, so anything that may be one is `mixed`.
fn substr_replace_result_type(input: &BuiltinSemanticInput<'_>) -> PhpType {
    match input.arg_types.first().map(PhpType::codegen_repr) {
        Some(PhpType::Array(_) | PhpType::AssocArray { .. } | PhpType::Mixed | PhpType::Union(_)) => {
            PhpType::Mixed
        }
        _ => PhpType::Str,
    }
}
