//! Purpose:
//! Rewrites the constructs of an included file's own top-level scope that php answers
//! differently from the function the file is compiled into.
//!
//! Called from:
//! - `super::engine_includes::resolve_include_stmt()` on each parsed included file.
//!
//! Key details:
//! - `func_num_args()`, `func_get_args()` and `func_get_arg()` throw php's `Error` in a file
//!   scope, even when the include sits inside a function.
//! - Where no object context can exist (top level or a plain function), `isset($this)` is
//!   false, `empty($this)` is true and any other use of `$this` throws.
//! - Function, class and closure bodies declared by the file keep their own rules.

use crate::fast_hash::FastSet as HashSet;
use crate::parser::ast::visit::{walk_nodes, walk_nodes_mut, Node, NodeMut};
use crate::parser::ast::{Expr, ExprKind, Stmt, StmtKind};
use crate::span::Span;
use crate::synthetic_class::{e_new_fq, e_str};

/// Applies the included-file scope rules to `stmts`; `this_bindable` keeps `$this` as written.
pub(super) fn apply(stmts: &mut [Stmt], this_bindable: bool) {
    let nested = nested_scope_exprs(stmts);
    walk_nodes_mut(stmts, &mut |node| {
        let NodeMut::Expr(expr) = node else {
            return;
        };
        if nested.contains(&(expr as *const Expr as usize)) {
            return;
        }
        if let Some(replacement) = replacement(expr, this_bindable) {
            *expr = replacement;
        }
    });
}

/// The addresses of every expression that belongs to a function, class or closure body.
fn nested_scope_exprs(stmts: &[Stmt]) -> HashSet<usize> {
    let mut nested = HashSet::default();
    walk_nodes(stmts, &mut |node| match node {
        Node::Stmt(stmt) => match &stmt.kind {
            StmtKind::FunctionDecl { body, .. } => mark(body, &mut nested),
            StmtKind::ClassDecl { methods, .. }
            | StmtKind::TraitDecl { methods, .. }
            | StmtKind::EnumDecl { methods, .. }
            | StmtKind::InterfaceDecl { methods, .. } => {
                for method in methods {
                    mark(&method.body, &mut nested);
                }
            }
            _ => {}
        },
        Node::Expr(expr) => {
            if let ExprKind::Closure { body, .. } = &expr.kind {
                mark(body, &mut nested);
            }
        }
    });
    nested
}

/// Records the address of every expression in `body`.
fn mark(body: &[Stmt], nested: &mut HashSet<usize>) {
    walk_nodes(body, &mut |node| {
        if let Node::Expr(expr) = node {
            nested.insert(expr as *const Expr as usize);
        }
    });
}

/// What `expr` must become in a file scope, or `None` when it keeps its meaning.
fn replacement(expr: &Expr, this_bindable: bool) -> Option<Expr> {
    let span = expr.span;
    match &expr.kind {
        ExprKind::This if !this_bindable => {
            Some(throw_error("Using $this when not in object context", span))
        }
        ExprKind::FunctionCall { name, args } => {
            let parts = &name.parts;
            let [function] = parts.as_slice() else {
                return None;
            };
            let function = function.to_ascii_lowercase();
            match function.as_str() {
                "func_num_args" if args.is_empty() => Some(throw_error(
                    "func_num_args() must be called from a function context",
                    span,
                )),
                "func_get_args" if args.is_empty() => Some(throw_error(
                    "func_get_args() cannot be called from the global scope",
                    span,
                )),
                "func_get_arg" if args.len() == 1 => {
                    // The argument is evaluated first, then the call throws.
                    let error = throw_error(
                        "func_get_arg() cannot be called from the global scope",
                        span,
                    );
                    Some(Expr::new(
                        ExprKind::ArrayLiteral(vec![args[0].clone(), error]),
                        span,
                    ))
                }
                "isset" if !this_bindable && args.iter().any(is_this) => {
                    Some(Expr::new(ExprKind::BoolLiteral(false), span))
                }
                "empty" if !this_bindable && args.iter().any(is_this) => {
                    Some(Expr::new(ExprKind::BoolLiteral(true), span))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether `expr` is `$this` itself.
fn is_this(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::This)
}

/// `throw new \Error(message)` as an expression.
fn throw_error(message: &str, span: Span) -> Expr {
    let mut error = e_new_fq("Error", vec![e_str(message)]);
    error.span = span;
    Expr::new(ExprKind::Throw(Box::new(error)), span)
}
