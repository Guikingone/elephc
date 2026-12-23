//! Purpose:
//! Lowers a strict `in_array()` over a literal list of scalars as the equivalent `match`, so the
//! list is not allocated and filled again on every call (php keeps such a literal immutable).
//!
//! Called from:
//! - `super::function_calls::lower_function_call_unviewed()`, before ordinary builtin lowering.
//!
//! Key details:
//! - Only the exact shape `in_array($needle, [<scalar literals>], true)`: positional arguments,
//!   no keys and no spreads. `match` compares strictly and evaluates its subject once, as
//!   `in_array()` with `strict` does; loose membership keeps the runtime scan.

use crate::names::{php_symbol_key, Name};
use crate::parser::ast::{Expr, ExprKind};
use crate::synthetic_class::e_match;

use super::*;

/// The longest literal list turned into comparisons.
const MAX_LITERALS: usize = 32;

/// Lowers the call when it is a strict scan of a literal scalar list, else returns `None`.
pub(super) fn lower_literal_in_array(
    ctx: &mut LoweringContext<'_, '_>,
    name: &Name,
    args: &[Expr],
    expr: &Expr,
) -> Option<LoweredValue> {
    if php_symbol_key(name.as_str().trim_start_matches('\\')) != "in_array" || args.len() != 3 {
        return None;
    }
    if !matches!(args[2].kind, ExprKind::BoolLiteral(true)) {
        return None;
    }
    if matches!(args[0].kind, ExprKind::Spread(_) | ExprKind::NamedArg { .. }) {
        return None;
    }
    let ExprKind::ArrayLiteral(items) = &args[1].kind else {
        return None;
    };
    let scalar = |item: &Expr| {
        matches!(
            item.kind,
            ExprKind::StringLiteral(_)
                | ExprKind::IntLiteral(_)
                | ExprKind::FloatLiteral(_)
                | ExprKind::BoolLiteral(_)
                | ExprKind::Null
        )
    };
    if items.is_empty() || items.len() > MAX_LITERALS || !items.iter().all(scalar) {
        return None;
    }
    let found = Expr::new(ExprKind::BoolLiteral(true), expr.span);
    let missing = Expr::new(ExprKind::BoolLiteral(false), expr.span);
    let mut synthetic = e_match(args[0].clone(), vec![(items.clone(), found)], Some(missing));
    synthetic.span = expr.span;
    Some(lower_expr(ctx, &synthetic))
}
