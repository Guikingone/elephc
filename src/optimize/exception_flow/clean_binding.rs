//! Purpose:
//! Proves that one resolved call binds its arguments without raising, so a callee whose only
//! entry boundary is scalar `int` coercion does not keep a handler around such a call alive.
//!
//! Called from:
//! - `ExceptionFlowAnalysis` summary computation and its direct function and method call queries.
//!
//! Key details:
//! - A callee summary carries the parameter-coercion `TypeError` for every caller; the body-only
//!   summary is recorded next to it and used only where the arguments prove the coercion cannot fail.
//! - Anything not proven (spread, unknown or repeated name, missing parameter, non-literal value
//!   for an `int` parameter, object or by-reference boundary) keeps the conservative summary.

use super::*;

/// Returns whether scalar `int` parameters are the only runtime boundary this signature has.
pub(super) fn only_int_parameter_boundary(signature: &FunctionSig) -> bool {
    let declared = |index: usize| signature.declared_params.get(index).copied().unwrap_or(false);
    let by_ref = |index: usize| signature.ref_params.get(index).copied().unwrap_or(false);
    signature.variadic.is_none()
        && declared_entry_check(signature).is_none()
        && !declares_nominal_object_boundary(&signature.return_type)
        && signature.params.iter().all(|(_, ty)| !declares_nominal_object_boundary(ty))
        && signature.params.iter().enumerate().any(|(index, (_, ty))| {
            declared(index) && declares_int_coercion_boundary(ty)
        })
        && signature.params.iter().enumerate().all(|(index, (_, ty))| {
            !(declared(index) && by_ref(index))
                || !matches!(ty, PhpType::Float | PhpType::Str | PhpType::Bool)
        })
}

/// Returns whether these arguments bind every parameter of `signature` without any runtime error.
pub(super) fn binds_cleanly(signature: &FunctionSig, args: &[Expr]) -> bool {
    let mut bound = vec![false; signature.params.len()];
    for (position, arg) in args.iter().enumerate() {
        let (index, value) = match &arg.kind {
            ExprKind::Spread(_) => return false,
            ExprKind::NamedArg { name, value } => {
                let Some(index) = signature.params.iter().position(|(param, _)| param == name) else {
                    return false;
                };
                (index, value.as_ref())
            }
            _ => (position, arg),
        };
        // A positional argument past the last parameter is evaluated and ignored.
        let Some(slot) = bound.get_mut(index) else { continue };
        if std::mem::replace(slot, true) {
            return false;
        }
        let ty = &signature.params[index].1;
        let coerces = signature.declared_params.get(index).copied().unwrap_or(false)
            && declares_int_coercion_boundary(ty);
        if coerces && (signature.ref_params.get(index).copied().unwrap_or(false) || !is_int_literal(value)) {
            return false;
        }
    }
    bound.iter().enumerate().all(|(index, bound)| {
        *bound || signature.defaults.get(index).is_some_and(Option::is_some)
    })
}

/// Returns whether an argument is an integer literal, optionally negated.
fn is_int_literal(value: &Expr) -> bool {
    match &value.kind {
        ExprKind::IntLiteral(_) => true,
        ExprKind::Negate(inner) => matches!(inner.kind, ExprKind::IntLiteral(_)),
        _ => false,
    }
}

/// Collects every callee, keyed like the summary maps, that the clean-binding proof applies to.
pub(super) fn collect(
    functions: &HashMap<String, FunctionSig>,
    classes: &crate::fast_hash::FastMap<String, ClassInfo>,
) -> HashMap<String, FunctionSig> {
    let methods = classes.iter().flat_map(|(class_name, class)| {
        class.static_methods.iter().chain(class.methods.iter())
            .map(move |(method, signature)| (method_effect_key(class_name, method), signature))
    });
    functions.iter().map(|(name, signature)| (name.clone(), signature))
        .chain(methods)
        .filter(|(_, signature)| only_int_parameter_boundary(signature))
        .map(|(key, signature)| (key, signature.clone()))
        .collect()
}
