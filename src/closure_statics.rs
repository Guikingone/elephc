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
//! - A top-level `static $n = <init>;` of a closure body becomes a hidden local of a wrapper that
//!   runs at every evaluation of the closure expression, captured by reference:
//!   `(function (): Closure { $__elephc_cs_n = 0; return function () use (&$__elephc_cs_n) {
//!   $n = &$__elephc_cs_n; ... }; })()`. Every evaluation makes a fresh cell (closures made in a
//!   loop own one each), an assigned alias shares it, and the hidden capture is what
//!   `ReflectionFunction::getStaticVariables()` lists.
//! - A constant initializer is evaluated by the wrapper, as php has evaluated it when the closure
//!   is created. Any other (`strlen("ab")`) leaves the cell null and sets a hidden `__elephc_ci_`
//!   flag false; the statement's place in the body runs the initializer once, on first use.
//! - `clone`, `Closure::bind`, `bindTo` and `call` all go through `__rt_closure_bind`, which gives
//!   a copy a cell of its own for every hidden `__elephc_cs_` / `__elephc_ci_` capture, holding the
//!   current value, as php copies the statics of a cloned or rebound closure.

use crate::parser::ast::visit::{walk_nodes_mut, NodeMut};
use crate::parser::ast::{Expr, ExprKind, Program, Stmt, StmtKind};

/// Prefix of the hidden capture that carries one closure static; reflection strips it.
pub const CLOSURE_STATIC_PREFIX: &str = "__elephc_cs_";

/// Prefix of the hidden "initialised" flag of a lazily initialised closure static. Same length
/// and `__elephc_c` stem as the cell prefix: `__rt_closure_bind` copies both cells on a clone.
pub const CLOSURE_STATIC_FLAG_PREFIX: &str = "__elephc_ci_";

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

/// Name of the function answering the initial value of a named function's or method's `static`
/// variable before its first call (`ReflectionFunction::getStaticVariables()` reads it).
pub const STATIC_INIT_FUNCTION: &str = "__elephc_static_init";

/// Adds `__elephc_static_init(string $function, string $variable): mixed`, whose branches return
/// the constant initializer of every named function's and method's `static` variable, keyed by
/// the function's IR name (`g`, `Class::method`). A static whose initializer is not constant has
/// no branch and answers null, as php reports it before its first call. The initializer stays
/// inline in its function too: the first call pays nothing extra.
pub fn add_static_initializers(mut program: Program) -> Program {
    use crate::synthetic_class::{
        e_binop, e_str, e_var, function, s_if, s_return, t_mixed,
    };
    use crate::parser::ast::BinOp;
    let mut branches: Vec<Stmt> = Vec::new();
    let mut collect = |function_key: String, body: &[Stmt]| {
        for stmt in body {
            let StmtKind::StaticVar { name, init } = &stmt.kind else {
                continue;
            };
            if !is_constant_initializer(init) {
                continue;
            }
            branches.push(s_if(
                e_binop(
                    e_binop(e_var("__k"), BinOp::StrictEq, e_str(&function_key)),
                    BinOp::And,
                    e_binop(e_var("__v"), BinOp::StrictEq, e_str(name)),
                ),
                vec![s_return(init.clone())],
                vec![],
                None,
            ));
        }
    };
    for stmt in &program {
        match &stmt.kind {
            StmtKind::FunctionDecl { name, body, type_params, .. } if type_params.is_empty() => {
                collect(name.clone(), body);
            }
            StmtKind::ClassDecl { name, methods, generics: None, .. } => {
                for method in methods {
                    if method.has_body && method.type_params.is_empty() {
                        collect(format!("{name}::{}", method.name), &method.body);
                    }
                }
            }
            _ => {}
        }
    }
    branches.push(s_return(crate::synthetic_class::e_null()));
    program.push(
        function(STATIC_INIT_FUNCTION)
            .param("__k", crate::parser::ast::TypeExpr::Str)
            .param("__v", crate::parser::ast::TypeExpr::Str)
            .returns(t_mixed())
            .body(branches)
            .build(),
    );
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

/// Wraps one closure expression whose body declares top-level `static` variables.
fn wrap_closure(expr: &mut Expr) -> Option<Expr> {
    use crate::synthetic_class::{e_assign, e_bool, e_not, e_null, e_var, s_assign, s_if, s_expr};
    let ExprKind::Closure { body, is_arrow: false, capture_refs, .. } = &expr.kind else {
        return None;
    };
    if capture_refs.iter().any(|name| name.starts_with(CLOSURE_STATIC_PREFIX)) {
        return None;
    }
    // (name, initializer, constant?)
    let statics: Vec<(String, Expr, bool)> = body
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::StaticVar { name, init } => {
                Some((name.clone(), init.clone(), is_constant_initializer(init)))
            }
            _ => None,
        })
        .collect();
    if statics.is_empty() {
        return None;
    }
    let span = expr.span;
    let mut wrapper = expr.clone();
    let ExprKind::Closure { body, captures, capture_refs, .. } = &mut expr.kind else {
        return None;
    };
    let cell = |name: &str| format!("{CLOSURE_STATIC_PREFIX}{name}");
    let flag = |name: &str| format!("{CLOSURE_STATIC_FLAG_PREFIX}{name}");
    for (name, _, constant) in &statics {
        captures.push(cell(name));
        capture_refs.push(cell(name));
        if !constant {
            captures.push(flag(name));
            capture_refs.push(flag(name));
        }
    }
    // Each `static` statement turns into the rebinding of its local to the hidden cell; a
    // lazily initialised one first runs its initializer, once per closure object.
    let old_body = std::mem::take(body);
    for stmt in old_body {
        let StmtKind::StaticVar { name, init } = &stmt.kind else {
            body.push(stmt);
            continue;
        };
        let constant = is_constant_initializer(init);
        if !constant {
            body.push(s_if(
                e_not(e_var(&flag(name))),
                vec![
                    s_assign(&flag(name), e_bool(true)),
                    s_expr(e_assign(e_var(&cell(name)), init.clone())),
                ],
                vec![],
                None,
            ));
        }
        body.push(Stmt::new(
            StmtKind::RefAssign {
                target: name.clone(),
                source: Expr::new(ExprKind::Variable(cell(name)), span),
            },
            span,
        ));
    }
    let inner = expr.clone();

    let mut wrapper_body: Vec<Stmt> = Vec::new();
    for (name, init, constant) in statics {
        if constant {
            wrapper_body.push(Stmt::new(StmtKind::Assign { name: cell(&name), value: init }, span));
        } else {
            wrapper_body.push(s_assign(&cell(&name), e_null()));
            wrapper_body.push(s_assign(&flag(&name), e_bool(false)));
        }
    }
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
        // The IIFE hands a Closure back: typing it keeps `clone $f` and `$f->bindTo()` on the
        // closure path instead of a boxed value of unknown shape.
        *return_type = Some(crate::parser::ast::TypeExpr::Named(
            crate::names::Name::unqualified("Closure"),
        ));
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

    /// Every top-level static becomes a hidden by-reference capture, a lazily initialised one
    /// with its flag.
    #[test]
    fn constant_statics_become_hidden_captures_and_the_others_stay() {
        let program = give_closures_their_statics(parse_php(
            "<?php\n$f = function () { static $n = 0; static $m = [1, 2]; static $l = strlen('ab'); return ++$n; };\n",
        ));
        assert_eq!(shape(&program), (0, 3));
    }
}
