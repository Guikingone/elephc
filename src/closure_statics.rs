//! Purpose:
//! Gives every closure OBJECT its own copy of the `static` variables its body declares, as php
//! does.
//!
//! Called from:
//! - `crate::pipeline::compile()`, before the type checker reads the declarations.
//!
//! Key details:
//! - A closure body compiles to one function, and a function's statics are one data cell per
//!   (function, variable): two closures made from the same declaration shared a counter, so
//!   `$a(); $a(); $b();` gave `$b` the value 3 where php gives 1.
//! - A top-level `static $n = <constant expression>;` of a closure body becomes a hidden local
//!   of a wrapper that runs at every evaluation of the closure expression, captured by
//!   reference: `(function () { $__elephc_cs_n = 0; return function () use (&$__elephc_cs_n) {
//!   $n = &$__elephc_cs_n; ... }; })()`. Every evaluation makes a fresh cell, an assigned alias
//!   shares it, and the hidden capture is what `ReflectionFunction::getStaticVariables()` lists.
//! - Only a constant initializer is rewritten: php has already evaluated it when the closure is
//!   created, so the cell can hold it from the start. A non-constant one (`strlen("abc")`, which
//!   php runs at the first call) keeps the shared cell until the lazily initialized form exists.
//! - A cloned closure still shares its statics with the original (php copies them).

use crate::parser::ast::visit::{walk_nodes_mut, NodeMut};
use crate::parser::ast::{Expr, ExprKind, Program, Stmt, StmtKind};

/// Prefix of the hidden capture that carries one closure static; reflection strips it.
pub const CLOSURE_STATIC_PREFIX: &str = "__elephc_cs_";

/// Applies the rewrite to every closure expression of `program`.
pub fn give_closures_their_statics(mut program: Program) -> Program {
    walk_nodes_mut(&mut program, &mut |node| {
        let NodeMut::Expr(expr) = node else {
            return;
        };
        if let Some(wrapped) = wrap_closure(expr) {
            *expr = wrapped;
        }
    });
    program
}

/// Whether `expr` is a constant expression php evaluates when the closure is created.
fn is_constant_initializer(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::StringLiteral(_)
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral(_)
        | ExprKind::BoolLiteral(_)
        | ExprKind::Null
        | ExprKind::ConstRef(_) => true,
        ExprKind::Negate(inner) => is_constant_initializer(inner),
        ExprKind::BinaryOp { left, right, .. } => {
            is_constant_initializer(left) && is_constant_initializer(right)
        }
        ExprKind::ArrayLiteral(items) => items.iter().all(is_constant_initializer),
        ExprKind::ArrayLiteralAssoc(items) => items
            .iter()
            .all(|(key, value)| is_constant_initializer(key) && is_constant_initializer(value)),
        _ => false,
    }
}

/// Wraps one closure expression whose body declares constant-initialized statics.
fn wrap_closure(expr: &mut Expr) -> Option<Expr> {
    let ExprKind::Closure { body, is_arrow: false, capture_refs, .. } = &expr.kind else {
        return None;
    };
    let statics: Vec<(String, Expr)> = body
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::StaticVar { name, init } if is_constant_initializer(init) => {
                Some((name.clone(), init.clone()))
            }
            _ => None,
        })
        .collect();
    if statics.is_empty() || capture_refs.iter().any(|name| name.starts_with(CLOSURE_STATIC_PREFIX)) {
        return None;
    }
    let span = expr.span;
    let mut wrapper = expr.clone();
    let ExprKind::Closure { body, captures, capture_refs, .. } = &mut expr.kind else {
        return None;
    };
    let hidden = |name: &str| format!("{CLOSURE_STATIC_PREFIX}{name}");
    let mut rebound: Vec<Stmt> = Vec::new();
    for (name, _) in &statics {
        captures.push(hidden(name));
        capture_refs.push(hidden(name));
        rebound.push(Stmt::new(
            StmtKind::RefAssign {
                target: name.clone(),
                source: Expr::new(ExprKind::Variable(hidden(name)), span),
            },
            span,
        ));
    }
    let declared: Vec<&str> = statics.iter().map(|(name, _)| name.as_str()).collect();
    body.retain(|stmt| {
        !matches!(&stmt.kind, StmtKind::StaticVar { name, init }
            if declared.contains(&name.as_str()) && is_constant_initializer(init))
    });
    rebound.append(body);
    *body = rebound;
    let inner = expr.clone();

    let mut wrapper_body: Vec<Stmt> = statics
        .into_iter()
        .map(|(name, init)| {
            Stmt::new(StmtKind::Assign { name: hidden(&name), value: init }, span)
        })
        .collect();
    wrapper_body.push(Stmt::new(StmtKind::Return(Some(inner)), span));
    if let ExprKind::Closure {
        params,
        param_attributes,
        variadic,
        variadic_by_ref,
        variadic_type,
        return_type,
        body,
        is_arrow,
        by_ref_return,
        ..
    } = &mut wrapper.kind
    {
        params.clear();
        param_attributes.clear();
        *variadic = None;
        *variadic_by_ref = false;
        *variadic_type = None;
        *return_type = None;
        *body = wrapper_body;
        *is_arrow = false;
        *by_ref_return = false;
    }
    Some(Expr::new(
        ExprKind::ExprCall { callee: Box::new(wrapper), args: Vec::new() },
        span,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses a fixture program.
    fn parse_php(source: &str) -> Program {
        let tokens = crate::lexer::tokenize(source).expect("fixture must tokenize");
        crate::parser::parse_internal(&tokens).expect("fixture must parse")
    }

    /// Counts the `static` declarations and hidden captures a rewritten program carries.
    fn shape(program: &Program) -> (usize, usize) {
        let (mut statics, mut hidden) = (0, 0);
        crate::parser::ast::visit::walk_nodes(program, &mut |node| match node {
            crate::parser::ast::visit::Node::Stmt(stmt) => {
                if matches!(stmt.kind, StmtKind::StaticVar { .. }) {
                    statics += 1;
                }
            }
            crate::parser::ast::visit::Node::Expr(expr) => {
                if let ExprKind::Closure { capture_refs, .. } = &expr.kind {
                    hidden += capture_refs
                        .iter()
                        .filter(|name| name.starts_with(CLOSURE_STATIC_PREFIX))
                        .count();
                }
            }
        });
        (statics, hidden)
    }

    /// A constant-initialized static moves into a hidden by-reference capture, a lazily
    /// initialized one stays.
    #[test]
    fn constant_statics_become_hidden_captures_and_the_others_stay() {
        let program = give_closures_their_statics(parse_php(
            "<?php\n$f = function () { static $n = 0; static $m = [1, 2]; static $l = strlen('ab'); return ++$n; };\n",
        ));
        assert_eq!(shape(&program), (1, 2));
    }
}
