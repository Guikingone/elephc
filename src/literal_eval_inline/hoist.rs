//! Purpose:
//! Moves a literal `eval` that stands inside a larger expression into a temporary of its own ahead
//! of the statement, so `super::InlineEval` can compile it like `$x = eval('...');`.
//!
//! Called from:
//! - `super::InlineEval::transform_stmt()`.
//!
//! Key details:
//! - Only an `eval` php evaluates before anything observable is moved. An operand that runs
//!   before it is moved into a temporary ahead of it (a binary operand) or must be an
//!   effect-free literal (a call argument, which may be bound by reference).
//! - php resolves the callee before it evaluates the arguments. An eval leaves a call's arguments
//!   only when the file shows the target exists (`targets::Targets`); a method call's receiver
//!   is copied ahead of the eval and refused there when it is not an object.
//! - An operand php may skip (`&&`, `||`, `??`, `?:`, a ternary branch) becomes an `if` that
//!   computes it only when php would, and `@expr` becomes a `try` with `error_reporting`
//!   masked around it, as php masks it.
//! - The walk never enters a loop condition or an `elseif`.

use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) use targets::Targets;

use crate::parser::ast::visit::{walk_nodes, Node};
use crate::parser::ast::{BinOp, CastType, Expr, ExprKind, Stmt, StmtKind};
use crate::span::Span;

mod targets;

/// Numbers the temporaries the hoisting introduces.
static HOIST_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A fresh compiler-owned temporary name. It may be read several times, so it must not carry the
/// prefix of an eval's own one-read value (`ir_lower::scoped_writes::take_include_value`).
fn next_temporary() -> String {
    crate::names::generated_local_name(&format!(
        "__elephc_hoist_{}",
        HOIST_COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

/// The error levels `@` leaves reported: the fatal ones.
const SILENCE_MASK: i64 = 4437;

/// Splits `stmt` into the statements computing the operands up to its first inner `eval` that
/// `compiles` accepts, that eval's value, and the statement reading the temporary, which is last.
/// Returns `None` when the statement holds no such eval.
pub(super) fn split_leading_eval(
    stmt: &Stmt,
    compiles: &dyn Fn(&Expr) -> bool,
    targets: &Targets,
) -> Option<Vec<Stmt>> {
    let mut rewritten = stmt.clone();
    let tmp = next_temporary();
    let mut operands = Vec::new();
    let mut take = Take { compiles, targets, tmp: &tmp, operands: &mut operands, at: stmt };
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
    let mut split = operands;
    split.extend(found);
    split.push(rewritten);
    Some(split)
}

/// The state of one search for the eval to move.
struct Take<'a> {
    /// Whether an expression is an `eval` the inline pass compiles.
    compiles: &'a dyn Fn(&Expr) -> bool,
    /// The callees the file shows to exist.
    targets: &'a Targets,
    /// The temporary that replaces the eval.
    tmp: &'a str,
    /// Statements computing the operands moved ahead of the eval, in evaluation order.
    operands: &'a mut Vec<Stmt>,
    /// The statement being split, whose position and profile the new statements carry.
    at: &'a Stmt,
}

impl Take<'_> {
    /// Like [`Take::from`], for a position `InlineEval` already compiles: an eval standing there
    /// directly is left alone.
    fn from_inner(&mut self, expr: &mut Expr, compiles: &dyn Fn(&Expr) -> bool) -> Option<Vec<Stmt>> {
        if compiles(expr) {
            return None;
        }
        self.from(expr)
    }

    /// Replaces what `expr` evaluates first that holds an eval by the temporary and returns the
    /// statements assigning it.
    fn from(&mut self, expr: &mut Expr) -> Option<Vec<Stmt>> {
        if (self.compiles)(expr) {
            let value = self.replace(expr);
            return Some(vec![self.set(self.tmp, value)]);
        }
        if let ExprKind::ErrorSuppress(inner) = &expr.kind {
            if !self.holds_eval(inner) {
                return None;
            }
            let silenced = self.replace(expr);
            return Some(self.silenced(silenced));
        }
        match &mut expr.kind {
            ExprKind::BinaryOp { left, op, right } => {
                if let Some(found) = self.from(left) {
                    return Some(found);
                }
                if matches!(op, BinOp::And | BinOp::Or | BinOp::NullCoalesce) {
                    if !self.holds_eval(right) {
                        return None;
                    }
                    let (op, left, right) = (op.clone(), (**left).clone(), (**right).clone());
                    self.replace(expr);
                    return Some(match op {
                        BinOp::And => self.guarded(boolean(left), |read| read, boolean(right)),
                        BinOp::Or => self.guarded(boolean(left), not, boolean(right)),
                        _ => self.coalesced(left, right),
                    });
                }
                let before = self.operands.len();
                let found = self.from(right)?;
                // php reads a bare variable only when the operator runs, after the eval.
                if !is_effect_free_literal(left) && !matches!(left.kind, ExprKind::Variable(_)) {
                    let name = next_temporary();
                    let variable = Expr::new(ExprKind::Variable(name.clone()), left.span);
                    let moved = std::mem::replace(&mut **left, variable);
                    let moved = self.set(&name, moved);
                    self.operands.insert(before, moved);
                }
                Some(found)
            }
            ExprKind::NullCoalesce { value, default } => {
                if let Some(found) = self.from(value) {
                    return Some(found);
                }
                if !self.holds_eval(default) {
                    return None;
                }
                let (value, default) = ((**value).clone(), (**default).clone());
                self.replace(expr);
                Some(self.coalesced(value, default))
            }
            ExprKind::ShortTernary { value, default } => {
                if let Some(found) = self.from(value) {
                    return Some(found);
                }
                if !self.holds_eval(default) {
                    return None;
                }
                let (value, default) = ((**value).clone(), (**default).clone());
                self.replace(expr);
                Some(self.guarded(value, not, default))
            }
            ExprKind::Ternary { condition, then_expr, else_expr } => {
                if let Some(found) = self.from(condition) {
                    return Some(found);
                }
                if !self.holds_eval(then_expr) && !self.holds_eval(else_expr) {
                    return None;
                }
                let condition = (**condition).clone();
                let then_value = (**then_expr).clone();
                let else_value = (**else_expr).clone();
                self.replace(expr);
                let branch = crate::synthetic_class::s_if(
                    condition,
                    vec![self.set(self.tmp, then_value)],
                    Vec::new(),
                    Some(vec![self.set(self.tmp, else_value)]),
                );
                Some(vec![self.place(branch)])
            }
            ExprKind::Assignment { target, value, prelude, .. }
                if prelude.is_empty() && matches!(target.kind, ExprKind::Variable(_)) =>
            {
                self.from(value)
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
            ExprKind::Match { subject: inner, .. }
            | ExprKind::PropertyAccess { object: inner, .. } => self.from(inner),
            ExprKind::ArrayAccess { array, .. } => self.from(array),
            ExprKind::MethodCall { object, method, args } => {
                if let Some(found) = self.from(object) {
                    return Some(found);
                }
                // The receiver is read before the arguments: only a variable can be copied first.
                if !matches!(object.kind, ExprKind::Variable(_) | ExprKind::This) {
                    return None;
                }
                let before = self.operands.len();
                let found = self.from_list(args)?;
                if matches!(object.kind, ExprKind::Variable(_)) {
                    let receiver = self.receiver(object, method);
                    self.operands.splice(before..before, receiver);
                }
                Some(found)
            }
            ExprKind::FunctionCall { name, args } if self.targets.function(name) => {
                self.from_list(args)
            }
            ExprKind::StaticMethodCall { receiver, method, args }
                if self.targets.static_method(receiver, method) =>
            {
                self.from_list(args)
            }
            ExprKind::NewObject { class_name, args } if self.targets.class(class_name) => {
                self.from_list(args)
            }
            ExprKind::ArrayLiteral(args) => self.from_list(args),
            _ => None,
        }
    }

    /// Copies the variable receiver of `->method()` into a temporary ahead of the arguments, so
    /// an eval that reassigns it does not change the object called, and raises php's error there
    /// when it holds no object. `object` becomes a read of the temporary.
    fn receiver(&self, object: &mut Expr, method: &str) -> Vec<Stmt> {
        use crate::synthetic_class::{e_binop, e_call, e_new_fq, e_not, e_str, e_var, s_if, s_throw};
        let span = object.span;
        let name = next_temporary();
        let variable = Expr::new(ExprKind::Variable(name.clone()), span);
        let moved = std::mem::replace(object, variable);
        let boolean_name = Expr::new(
            ExprKind::Ternary {
                condition: Box::new(e_var(&name)),
                then_expr: Box::new(e_str("true")),
                else_expr: Box::new(e_str("false")),
            },
            span,
        );
        let kind = Expr::new(
            ExprKind::Ternary {
                condition: Box::new(e_call("is_bool", vec![e_var(&name)])),
                then_expr: Box::new(boolean_name),
                else_expr: Box::new(e_call("get_debug_type", vec![e_var(&name)])),
            },
            span,
        );
        let message = e_binop(
            e_str(&format!("Call to a member function {method}() on ")),
            BinOp::Concat,
            kind,
        );
        let mut error = e_new_fq("\\Error", vec![message]);
        error.span = self.at.span;
        let refused = s_if(
            e_not(e_call("is_object", vec![e_var(&name)])),
            vec![self.place(s_throw(error))],
            Vec::new(),
            None,
        );
        vec![self.set(&name, moved), self.place(refused)]
    }

    /// Searches an argument or element list up to the first entry that is not a literal.
    fn from_list(&mut self, list: &mut [Expr]) -> Option<Vec<Stmt>> {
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

    /// Whether an eval the inline pass compiles stands anywhere in `expr`.
    fn holds_eval(&self, expr: &Expr) -> bool {
        let probe = [Stmt::new(StmtKind::ExprStmt(expr.clone()), expr.span)];
        let mut found = false;
        walk_nodes(&probe, &mut |node| {
            if let Node::Expr(expr) = node {
                found |= (self.compiles)(expr);
            }
        });
        found
    }

    /// Puts the temporary where `expr` stood and returns what was there.
    fn replace(&self, expr: &mut Expr) -> Expr {
        let variable = Expr::new(ExprKind::Variable(self.tmp.to_string()), expr.span);
        std::mem::replace(expr, variable)
    }

    /// An assignment placed at the statement being split.
    fn set(&self, name: &str, value: Expr) -> Stmt {
        self.place(crate::synthetic_class::s_assign(name, value))
    }

    /// Gives `stmt` the position and profile of the statement being split.
    fn place(&self, mut stmt: Stmt) -> Stmt {
        stmt.span = self.at.span;
        stmt.source_mode = self.at.source_mode;
        stmt.strict_types = self.at.strict_types;
        stmt
    }

    /// `$tmp = first; if (test($tmp)) { $tmp = second; }`.
    fn guarded(&self, first: Expr, test: impl Fn(Expr) -> Expr, second: Expr) -> Vec<Stmt> {
        let read = Expr::new(ExprKind::Variable(self.tmp.to_string()), first.span);
        let branch = crate::synthetic_class::s_if(
            test(read),
            vec![self.set(self.tmp, second)],
            Vec::new(),
            None,
        );
        vec![self.set(self.tmp, first), self.place(branch)]
    }

    /// `value ?? default`: the value is read silently, the default only when it is null.
    fn coalesced(&self, value: Expr, default: Expr) -> Vec<Stmt> {
        let span = value.span;
        let value = Expr::new(
            ExprKind::NullCoalesce {
                value: Box::new(value),
                default: Box::new(Expr::new(ExprKind::Null, span)),
            },
            span,
        );
        let is_null = move |read: Expr| {
            let null = Expr::new(ExprKind::Null, span);
            crate::synthetic_class::e_binop(read, BinOp::StrictEq, null)
        };
        self.guarded(value, is_null, default)
    }

    /// `@inner`: `error_reporting` keeps the fatal levels only while `inner` runs, and php puts
    /// the previous level back unless `inner` set one of its own.
    fn silenced(&self, silenced: Expr) -> Vec<Stmt> {
        use crate::synthetic_class::{e_binop, e_call, e_int, e_var, s_expr, s_if};
        let span: Span = silenced.span;
        let ExprKind::ErrorSuppress(inner) = silenced.kind else {
            unreachable!("only an `@` expression is silenced");
        };
        let level = next_temporary();
        let current = || e_call("error_reporting", Vec::new());
        let masked = |value: Expr| e_binop(value, BinOp::BitAnd, e_int(SILENCE_MASK));
        let beyond = |value: Expr| e_binop(value, BinOp::BitAnd, e_int(!SILENCE_MASK));
        let still_silenced = e_binop(
            e_binop(beyond(current()), BinOp::StrictEq, e_int(0)),
            BinOp::And,
            e_binop(beyond(e_var(&level)), BinOp::StrictNotEq, e_int(0)),
        );
        let restore = s_if(
            still_silenced,
            vec![self.place(s_expr(e_call("error_reporting", vec![e_var(&level)])))],
            Vec::new(),
            None,
        );
        let mut compute = self.set(self.tmp, *inner);
        compute.span = span;
        let guarded = Stmt::new(
            StmtKind::Try {
                try_body: vec![compute],
                catches: Vec::new(),
                finally_body: Some(vec![self.place(restore)]),
            },
            self.at.span,
        );
        vec![
            self.set(&level, current()),
            self.place(s_expr(e_call("error_reporting", vec![masked(e_var(&level))]))),
            self.place(guarded),
        ]
    }
}

/// `(bool) expr`.
fn boolean(expr: Expr) -> Expr {
    let span = expr.span;
    Expr::new(ExprKind::Cast { target: CastType::Bool, expr: Box::new(expr) }, span)
}

/// `!expr`.
fn not(expr: Expr) -> Expr {
    crate::synthetic_class::e_not(expr)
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
