//! Purpose:
//! Decides how a runtime-dispatched method call fills an argument the site omits.
//! A literal is staged directly; any other default is evaluated by a compiled zero-argument helper.
//!
//! Called from:
//! - `crate::codegen::lower_inst::method_dispatch` when it builds its class candidates.
//! - `crate::ir_lower::function::lower_eval_native_default_helpers()` to lower the helpers needed.
//!
//! Key details:
//! - A candidate whose default is neither literal nor helper-backed is dropped from the dispatch,
//!   so every other default a call may omit must have a helper.

use crate::ir::Module;
use crate::types::PhpType;

/// Prefix every omitted-argument default helper's name starts with.
pub(crate) const PARAM_DEFAULT_HELPER_PREFIX: &str = "__elephc_param_default\\";

/// Name of the helper evaluating parameter `index` of `method_key` as declared by `class_id`.
pub(crate) fn param_default_helper_name(class_id: u64, method_key: &str, index: usize) -> String {
    format!("{PARAM_DEFAULT_HELPER_PREFIX}{class_id}\\{method_key}\\{index}")
}

/// Folds a constant-expression default to the literal it names, when that literal is one the
/// call staging can materialize; any other default is returned as written.
pub(crate) fn literalize_default(
    module: &Module,
    class_name: &str,
    default: Option<&crate::parser::ast::Expr>,
) -> Option<crate::parser::ast::Expr> {
    use super::const_default_values::{
        resolve_const_default, ConstDefaultContext, ConstDefaultValue, CONST_DEFAULT_BOOL,
        CONST_DEFAULT_EMPTY_ARRAY, CONST_DEFAULT_FLOAT, CONST_DEFAULT_INT, CONST_DEFAULT_NULL,
    };
    use crate::parser::ast::{Expr, ExprKind};
    let expr = default?;
    if matches!(
        expr.kind,
        ExprKind::Null
            | ExprKind::BoolLiteral(_)
            | ExprKind::IntLiteral(_)
            | ExprKind::StringLiteral(_)
            | ExprKind::ArrayLiteral(_)
    ) {
        return Some(expr.clone());
    }
    let context = ConstDefaultContext::for_class(module, class_name.trim_start_matches('\\'));
    let kind = match resolve_const_default(expr, &context)? {
        ConstDefaultValue::Scalar { kind, payload } => match kind {
            CONST_DEFAULT_NULL => ExprKind::Null,
            CONST_DEFAULT_BOOL => ExprKind::BoolLiteral(payload != 0),
            CONST_DEFAULT_INT => ExprKind::IntLiteral(payload),
            CONST_DEFAULT_FLOAT => ExprKind::FloatLiteral(f64::from_bits(payload as u64)),
            CONST_DEFAULT_EMPTY_ARRAY => ExprKind::ArrayLiteral(Vec::new()),
            _ => return Some(expr.clone()),
        },
        ConstDefaultValue::String(value) => ExprKind::StringLiteral(value),
        _ => return Some(expr.clone()),
    };
    Some(Expr::new(kind, expr.span))
}

/// Whether an omitted argument's declared default can be staged without evaluating PHP code.
///
/// A runtime-dispatched call (a `Mixed` or interface receiver) picks its method only once the
/// class is known, so it cannot run the checker's default planning. A literal default is the
/// value itself, and is all this path needs: `RecursiveIteratorIterator` calls
/// `$it->hasChildren()` with no argument, and Symfony Finder's override declares
/// `hasChildren(bool $allowLinks = false)`. Refusing that candidate left the iterator with
/// no implementation to call.
pub(crate) fn omitted_default_is_materializable(
    default: Option<&crate::parser::ast::Expr>,
    param_ty: &PhpType,
) -> bool {
    use crate::parser::ast::ExprKind;
    let Some(default) = default else {
        return false;
    };
    match (&default.kind, param_ty.codegen_repr()) {
        // Only the two null spellings the materializer below can stage: a boxed null and the
        // tagged scalar null. A `?array` slot is a raw container pointer and has neither.
        (ExprKind::Null, PhpType::Mixed | PhpType::TaggedScalar) => true,
        (ExprKind::BoolLiteral(_), PhpType::Bool) => true,
        (ExprKind::IntLiteral(_), PhpType::Int) => true,
        (ExprKind::StringLiteral(_), PhpType::Str) => true,
        // A parameter widened to `mixed` by its call sites (`basePath($path = '')` called with a
        // string and with an int elsewhere) still has the literal as its default; the call stages
        // it boxed. Without these arms the candidate was dropped, a call with the argument
        // omitted found no implementation, and php's `$this->basePath()` died as "Call to a
        // member function basePath() on null".
        (
            ExprKind::BoolLiteral(_) | ExprKind::IntLiteral(_) | ExprKind::StringLiteral(_),
            PhpType::Mixed,
        ) => true,
        // `withCommands(array $commands = [])` with its parameter widened to `mixed` by its call
        // sites: the empty array is staged boxed. Without this arm the candidate was dropped and
        // Laravel's `Application::configure()` died on "Call to a member function withCommands()
        // on null" -- every artisan command did.
        (ExprKind::ArrayLiteral(items), PhpType::Array(_) | PhpType::Mixed) => items.is_empty(),
        _ => false,
    }
}
