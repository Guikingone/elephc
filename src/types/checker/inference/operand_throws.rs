//! Purpose:
//! Records the operators whose operand types can make them raise at run time: a `TypeError` for
//! an array or a non-numeric string, or a warning an error handler turns into an exception.
//!
//! Called from:
//! - `Checker::infer_binary_op_type` and the unary and cast inference arms.
//!
//! Key details:
//! - Only the optimizer reads the set (`CheckResult::operand_throw_sites`): it keeps the `catch`
//!   around such an operator, and keeps the operator when its value is unused. Numbers, booleans
//!   and null are proven safe, so ordinary arithmetic is not pessimized.

use crate::parser::ast::{BinOp, CastType, Expr, ExprKind};
use crate::span::Span;
use crate::types::checker::Checker;
use crate::types::PhpType;

/// Whether a value of this type converts to a number without error or warning.
fn plain_number_type(ty: &PhpType) -> bool {
    match ty {
        PhpType::Int | PhpType::Float | PhpType::Bool | PhpType::False | PhpType::Void
        | PhpType::Narrow(_) => true,
        PhpType::Union(members) => members.iter().all(plain_number_type),
        _ => false,
    }
}

/// Whether comparing a value of this type runs no user code.
fn scalar_type(ty: &PhpType) -> bool {
    match ty {
        PhpType::Int | PhpType::Float | PhpType::Str | PhpType::Bool | PhpType::False
        | PhpType::Void | PhpType::Narrow(_) => true,
        PhpType::Union(members) => members.iter().all(scalar_type),
        _ => false,
    }
}

/// A numeric string literal, or an operator whose own site already answers for its operands and
/// whose value is a number.
fn plain_number_expr(expr: &Expr, ty: &PhpType) -> bool {
    match &expr.kind {
        ExprKind::StringLiteral(text) => {
            text.chars().all(|c| c.is_ascii_digit() || " .eE+-".contains(c))
                && text.trim().parse::<f64>().is_ok()
        }
        ExprKind::Negate(_) => true,
        // `+` is left out: on arrays it answers an array.
        ExprKind::BinaryOp { op, .. } if matches!(op, BinOp::Sub | BinOp::Mul | BinOp::Div
            | BinOp::Mod | BinOp::Pow | BinOp::ShiftLeft | BinOp::ShiftRight | BinOp::BitAnd
            | BinOp::BitOr | BinOp::BitXor) => true,
        _ => plain_number_type(ty),
    }
}

impl Checker {
    /// Marks `span` unless it is synthetic: every synthesized node shares the dummy span.
    fn record_operand_throw_site(&mut self, span: Span) {
        if span.line != 0 {
            self.operand_throw_sites.insert(span);
        }
    }

    /// Records an arithmetic, bitwise, concatenation or comparison operator whose operands may make it raise.
    pub(super) fn note_operand_throw_site(
        &mut self,
        expr: &Expr,
        op: &BinOp,
        left: (&Expr, &PhpType),
        right: (&Expr, &PhpType),
    ) {
        let safe = match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod | BinOp::Pow
            | BinOp::ShiftLeft | BinOp::ShiftRight | BinOp::BitAnd | BinOp::BitOr
            | BinOp::BitXor => {
                plain_number_expr(left.0, left.1) && plain_number_expr(right.0, right.1)
            }
            BinOp::Concat => [left.1, right.1]
                .into_iter()
                .all(|ty| matches!(ty, PhpType::Str) || plain_number_type(ty)),
            // An object compares through its handlers or `__toString()`, and an array may
            // hold one; scalars and null never raise.
            BinOp::Eq | BinOp::NotEq | BinOp::Lt | BinOp::Gt | BinOp::LtEq | BinOp::GtEq
            | BinOp::Spaceship => scalar_type(left.1) && scalar_type(right.1),
            _ => true,
        };
        if !safe {
            self.record_operand_throw_site(expr.span);
        }
    }

    /// Records, on the subject's span, a `switch` whose loose case comparison may run user code,
    /// so the optimizer keeps the comparisons and the `catch` around them.
    pub(in crate::types::checker) fn note_switch_throw_site(
        &mut self,
        subject: &Expr,
        subject_ty: &PhpType,
        value_ty: &PhpType,
    ) {
        if !(scalar_type(subject_ty) && scalar_type(value_ty)) {
            self.record_operand_throw_site(subject.span);
        }
    }

    /// Records a `++` or `--` of a variable that may hold an array or an object.
    pub(super) fn note_incdec_throw_site(&mut self, span: Span, ty: Option<&PhpType>) {
        if ty.is_some_and(|ty| !scalar_type(ty) && !ty.is_int_float_union()) {
            self.record_operand_throw_site(span);
        }
    }

    /// Records a unary minus or `~` whose operand may make it raise.
    pub(super) fn note_unary_throw_site(&mut self, expr: &Expr, bit_not: bool, inner: &Expr, ty: &PhpType) {
        let safe = if bit_not {
            matches!(ty, PhpType::Int | PhpType::Float | PhpType::Str)
        } else {
            plain_number_expr(inner, ty)
        };
        if !safe {
            self.record_operand_throw_site(expr.span);
        }
    }

    /// Records an `(int)` or `(float)` cast of a value that may be an object, which warns.
    pub(super) fn note_cast_throw_site(&mut self, span: Span, target: &CastType, source: &PhpType) {
        if matches!(target, CastType::Int | CastType::Float)
            && !matches!(source, PhpType::Int | PhpType::Float | PhpType::Bool | PhpType::Void
                | PhpType::Str | PhpType::Array(_) | PhpType::AssocArray { .. })
        {
            self.record_operand_throw_site(span);
        }
    }
}
