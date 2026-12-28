//! Purpose:
//! Home of the PHP `array_pad` builtin: its single-source registry declaration and semantic target.
//!
//! Called from:
//! - Checker, EIR, optimizer, ownership, and callable consumers through `crate::builtins::registry`.
//!
//! Key details:
//! - `check` reproduces the legacy rule: padding preserves the array shape, so the
//!   return type is the (array-or-assoc) first-argument type unchanged. A check hook is
//!   required both to reject a non-array first argument and to echo its type back.
//! - Arity (exactly 3 arguments) is validated by the registry's `check_arity` before
//!   the hook fires; the inline arity check from the legacy arm is not reproduced here.

use crate::builtins::spec::BuiltinCheckCtx;
use crate::errors::CompileError;
use crate::types::PhpType;

builtin! {
    contract: "array_pad",
    check: check,
    semantics: crate::builtins::semantics::runtime_fn_semantics(
        crate::ir::RuntimeFnId::ArrayPad,
    ),
}

/// Returns the (shape-preserving) array type for an `array_pad` call.
///
/// Padding keeps the array shape, so the first-argument array/assoc type is returned
/// unchanged. A gradual first argument -- `mixed`, a union with an array member, or a declared
/// `array` -- is only an array at run time: the call answers a declared PHP array and lowers
/// through `crate::array_gradual_prelude`, whose helper raises php's `TypeError` for a
/// non-array. A statically non-array argument is rejected. The first argument is re-inferred
/// here; the registry already inferred every argument once for side effects, and arity
/// (exactly 3) is pre-validated by the registry.
fn check(cx: &mut BuiltinCheckCtx) -> Result<PhpType, CompileError> {
    let ty = cx.checker.infer_type(&cx.args[0], cx.env)?;
    if matches!(ty, PhpType::Array(_) | PhpType::AssocArray { .. }) {
        let pad = cx.checker.infer_type(&cx.args[2], cx.env)?;
        return Ok(if native_pad_copies(&ty, &pad) { ty } else { PhpType::php_array() });
    }
    if crate::types::checker::builtins::array_arg_is_gradually_acceptable(&ty) || ty.is_php_array() {
        return Ok(PhpType::php_array());
    }
    Err(CompileError::new(
        cx.span,
        "array_pad() first argument must be array",
    ))
}

/// Whether the native helper answers `array_pad()` over `source` with a value of type `pad`.
///
/// It copies 8-byte slots of a list and fills them with a value of the list's own
/// representation, or pads a hash of integers. Any other call runs a prelude helper, whose
/// result is a boxed PHP array: answering the source's own type for it made the caller read
/// boxed slots through a typed element contract.
pub(crate) fn native_pad_copies(source: &PhpType, pad: &PhpType) -> bool {
    match source.codegen_repr() {
        PhpType::Array(element) => {
            let element = element.codegen_repr();
            element == pad.codegen_repr()
                && (matches!(
                    element,
                    PhpType::Int | PhpType::Bool | PhpType::Float | PhpType::Callable
                ) || element.is_refcounted())
        }
        _ => false,
    }
}
