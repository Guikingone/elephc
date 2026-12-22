//! Purpose:
//! Moves a literal `eval` that stands inside a larger expression into a temporary of its own ahead
//! of the statement, so `super::InlineEval` can compile it like `$x = eval('...');`.
//!
//! Called from:
//! - `super::InlineEval::transform_stmt()`.
//!
//! Key details:
//! - Only an `eval` php evaluates unconditionally and before anything observable is moved. An
//!   operand that runs before it is moved into a temporary ahead of it (a binary operand) or
//!   must be an effect-free literal (a call argument, which may be bound by reference).
//! - The walk never enters an operand that might not be evaluated, a loop condition, an `elseif`
//!   or `@expr` (hoisting out of it would lose the suppression).

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::parser::ast::{BinOp, Expr, ExprKind, Stmt, StmtKind};

/// Numbers the temporaries the hoisting introduces.
static HOIST_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A fresh compiler-owned temporary name.
fn next_temporary() -> String {
    crate::names::generated_local_name(&format!(
        "__elephc_eval_hoist_{}",
        HOIST_COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Splits `stmt` into assignments of the operands up to its first inner `eval` that `compiles`
/// accepts, that eval's own assignment, and the statement reading the temporary. Returns `None`
/// when the statement holds no such eval.
pub(super) fn split_leading_eval(stmt: &Stmt, compiles: &dyn Fn(&Expr) -> bool) -> Option<Vec<Stmt>> {
    let mut rewritten = stmt.clone();
    let tmp = next_temporary();
    let mut operands = Vec::new();
    let mut take = Take { compiles, tmp: &tmp, operands: &mut operands };
    let found = match &mut rewritten.kind {
        StmtKind::If { condition, .. } => take.from(condition),
        StmtKind::ExprStmt(expr) | StmtKind::Echo(expr) | StmtKind::Throw(expr) => {
            take.from_inner(expr, compiles)
        }
        StmtKind::Assign { value, .. } | StmtKind::Return(Some(value)) => take.from_inner(value, compiles),
        StmtKind::TypedAssign { value, .. }
        | StmtKind::ArrayPush { value, .. }
        | StmtKind::StaticVar { init: value, .. }
        | StmtKind::ListUnpack { value, .. } => take.from(value),
        StmtKind::Foreach { array, .. } => take.from(array),
        StmtKind::Switch { subject, .. } => take.from(subject),
        _ => None,
    }?;
    let mut split: Vec<Stmt> = operands
        .into_iter()
        .map(|(name, value)| assign(name, value, stmt))
        .collect();
    split.push(assign(tmp, found, stmt));
    split.push(rewritten);
    Some(split)
}

/// An assignment carrying the position and profile of the statement it was split from.
fn assign(name: String, value: Expr, from: &Stmt) -> Stmt {
    let mut stmt = Stmt::new(StmtKind::Assign { name, value }, from.span);
    stmt.source_mode = from.source_mode;
    stmt.strict_types = from.strict_types;
    stmt
}

/// The state of one search for the eval to move.
struct Take<'a> {
    /// Whether an expression is an `eval` the inline pass compiles.
    compiles: &'a dyn Fn(&Expr) -> bool,
    /// The temporary that replaces the eval.
    tmp: &'a str,
    /// Operands moved ahead of the eval, in evaluation order.
    operands: &'a mut Vec<(String, Expr)>,
}

impl Take<'_> {
    /// Like [`Take::from`], for a position `InlineEval` already compiles: an eval standing there
    /// directly is left alone.
    fn from_inner(&mut self, expr: &mut Expr, compiles: &dyn Fn(&Expr) -> bool) -> Option<Expr> {
        if compiles(expr) {
            return None;
        }
        self.from(expr)
    }

    /// Replaces the eval `expr` evaluates first with the temporary and returns it.
    fn from(&mut self, expr: &mut Expr) -> Option<Expr> {
        if (self.compiles)(expr) {
            let variable = Expr::new(ExprKind::Variable(self.tmp.to_string()), expr.span);
            return Some(std::mem::replace(expr, variable));
        }
        match &mut expr.kind {
            ExprKind::BinaryOp { left, op, right } => {
                if let Some(found) = self.from(left) {
                    return Some(found);
                }
                if matches!(op, BinOp::And | BinOp::Or | BinOp::NullCoalesce) {
                    return None;
                }
                let before = self.operands.len();
                let found = self.from(right)?;
                // php reads a bare variable only when the operator runs, after the eval.
                if !is_effect_free_literal(left) && !matches!(left.kind, ExprKind::Variable(_)) {
                    let name = next_temporary();
                    let variable = Expr::new(ExprKind::Variable(name.clone()), left.span);
                    self.operands.insert(before, (name, std::mem::replace(&mut **left, variable)));
                }
                Some(found)
            }
            ExprKind::Not(inner)
            | ExprKind::Negate(inner)
            | ExprKind::BitNot(inner)
            | ExprKind::Print(inner)
            | ExprKind::Throw(inner)
            | ExprKind::Clone(inner)
            | ExprKind::Spread(inner)
            | ExprKind::Cast { expr: inner, .. }
            | ExprKind::NamedArg { value: inner, .. }
            | ExprKind::InstanceOf { value: inner, .. } => self.from(inner),
            ExprKind::Ternary { condition: inner, .. }
            | ExprKind::Match { subject: inner, .. }
            | ExprKind::ShortTernary { value: inner, .. }
            | ExprKind::NullCoalesce { value: inner, .. }
            | ExprKind::PropertyAccess { object: inner, .. } => self.from(inner),
            ExprKind::ArrayAccess { array, .. } => self.from(array),
            ExprKind::MethodCall { object, args, .. } => {
                if let Some(found) = self.from(object) {
                    return Some(found);
                }
                // The receiver is read before the arguments: only a variable can stay in place.
                if !matches!(object.kind, ExprKind::Variable(_) | ExprKind::This) {
                    return None;
                }
                self.from_list(args)
            }
            ExprKind::FunctionCall { args, .. }
            | ExprKind::StaticMethodCall { args, .. }
            | ExprKind::NewObject { args, .. }
            | ExprKind::ArrayLiteral(args) => self.from_list(args),
            _ => None,
        }
    }

    /// Searches an argument or element list up to the first entry that is not a literal.
    fn from_list(&mut self, list: &mut [Expr]) -> Option<Expr> {
        for entry in list {
            if let Some(found) = self.from(entry) {
                return Some(found);
            }
            if !is_effect_free_literal(entry) {
                return None;
            }
        }
        None
    }
}

/// Whether evaluating `expr` can have no effect at all, so an eval after it may run first.
fn is_effect_free_literal(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::BoolLiteral(_)
            | ExprKind::IntLiteral(_)
            | ExprKind::FloatLiteral(_)
            | ExprKind::StringLiteral(_)
            | ExprKind::Null
    )
}
