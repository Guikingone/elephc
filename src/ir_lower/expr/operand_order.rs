//! Purpose:
//! Decides when a binary operation must evaluate its right operand before reading a plain
//! variable left operand.
//!
//! Called from:
//! - `numeric_binary`, `string_concat`, `comparisons` and `unary_logic` operand lowering.
//!
//! Key details:
//! - PHP fetches a compiled variable operand when the operation executes, after the right
//!   operand ran: `$a = 1; $a += ($a = 5);` gives 10, `$n += f()` sees what `f()` stored through
//!   `global $n`, and `$s . ($s = "y")` concatenates "y" twice. `$x OP= rhs` statements parse to
//!   `$x = $x OP rhs` and take the same path.
//! - Only right operands proven inert keep left-to-right lowering; everything else may write the
//!   variable through an alias, `global`, `eval` or a hook (`__toString`, `offsetGet`,
//!   `__clone`, a constructor, a suspended generator).

use crate::parser::ast::{BinOp, Expr, ExprKind};

/// Whether PHP reads the plain variable `left` only after evaluating `right`.
pub(crate) fn reads_variable_after_right(left: &Expr, right: &Expr) -> bool {
    match &left.kind {
        // `$this` is not reassignable, and superglobals are fetched in operand order.
        ExprKind::Variable(name) if name != "this" && !is_superglobal(name) => {
            !is_inert_operand(right)
        }
        _ => false,
    }
}

fn is_superglobal(name: &str) -> bool {
    matches!(name, "GLOBALS" | "_SERVER" | "_GET" | "_POST" | "_COOKIE" | "_FILES" | "_ENV"
        | "_REQUEST" | "_SESSION")
}

/// Whether evaluating `expr` can neither write a variable nor run user code: literals,
/// constants, plain variable reads, and numeric or comparison operators over such operands.
/// String conversion is excluded (`__toString`), as is everything else.
pub(crate) fn is_inert_operand(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::IntLiteral(_) | ExprKind::FloatLiteral(_) | ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_) | ExprKind::Null | ExprKind::ConstRef(_)
        | ExprKind::Variable(_) => true,
        ExprKind::Negate(inner) | ExprKind::Not(inner) | ExprKind::BitNot(inner) => {
            is_inert_operand(inner)
        }
        ExprKind::BinaryOp { left, op, right } => {
            let operands_inert = is_inert_operand(left) && is_inert_operand(right);
            match op {
                BinOp::Concat => operands_inert && is_literal(left) && is_literal(right),
                _ => operands_inert,
            }
        }
        _ => false,
    }
}

fn is_literal(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::IntLiteral(_) | ExprKind::FloatLiteral(_)
        | ExprKind::StringLiteral(_) | ExprKind::BoolLiteral(_) | ExprKind::Null)
}
