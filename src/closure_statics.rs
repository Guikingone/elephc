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
/// The compiler-synthesised function returning the current values of the statics a closure
/// captures by reference (kept in hidden globals), keyed like [`STATIC_INIT_FUNCTION`].
pub const STATIC_REF_FUNCTION: &str = "__elephc_static_ref";
/// The compiler-synthesised function returning the current value of one reference-bound static
/// (keyed function, variable) from its hidden global.
pub const STATIC_HIDDEN_FUNCTION: &str = "__elephc_static_hidden";
/// Suffix of the hidden "initialised" flag local the lowering gives a reference-bound static.
pub const STATIC_FLAG_SUFFIX: &str = "#static_initialized";

/// The hidden global that holds static `name` of `function` once some by-reference use names it:
/// the one place the lowering (`lower_reference_bound_static_var`) and reflection agree on.
pub fn reference_bound_static_storage(function: &str, name: &str) -> String {
    let mangled: String = function
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    // FNV-1a over the exact function name keeps two functions whose names mangle alike apart.
    let hash = function
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    format!("__elephc_static_{hash:016x}_{mangled}__{name}")
}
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
    let mut hidden_branches: Vec<Stmt> = Vec::new();
    let mut reference_branches: Vec<Stmt> = Vec::new();
    let mut collect = |function_key: String, using: Option<&str>, body: &[Stmt]| {
        // Statics a closure captures by reference live in hidden globals (see
        // `static_ref_capture`); their current value is read from there.
        let mut hidden: Vec<(String, String, Expr)> = Vec::new();
        hidden_statics(body, &mut hidden);
        // A static some by-reference use names is bound to a hidden global the lowering names
        // after the function (see `reference_bound_static_storage`); reflection reads it there
        // only when the table says the static is of that kind.
        for (_, local, _) in hidden.iter().filter(|(global, _, _)| global.is_empty()) {
            let storage = reference_bound_static_storage(&function_key, local);
            reference_branches.push(s_if(
                e_binop(
                    e_binop(e_var("__k"), BinOp::StrictEq, e_str(&function_key)),
                    BinOp::And,
                    e_binop(e_var("__v"), BinOp::StrictEq, e_str(local)),
                ),
                vec![
                    crate::synthetic_class::s_global(&storage),
                    s_return(e_var(&storage)),
                ],
                vec![],
                None,
            ));
        }
        if hidden.iter().any(|(global, _, _)| !global.is_empty()) {
            let mut stmts: Vec<Stmt> = Vec::new();
            let mut entries = Vec::new();
            for (global, local, source) in hidden {
                if global.is_empty() {
                    // Kept in declaration order; the reflector fills it from the table.
                    entries.push((e_str(&local), crate::synthetic_class::e_null()));
                    continue;
                }
                stmts.push(crate::synthetic_class::s_global(&global));
                let value = match (&source.kind, using) {
                    (ExprKind::ArrayAccess { array, .. }, Some(class)) => {
                        crate::synthetic_class::e_null_coalesce(
                            crate::synthetic_class::e_index(*array.clone(), e_str(class)),
                            crate::synthetic_class::e_null(),
                        )
                    }
                    _ => source,
                };
                entries.push((e_str(&local), value));
            }
            stmts.push(s_return(crate::synthetic_class::e_array_assoc(entries)));
            hidden_branches.push(s_if(
                e_binop(e_var("__k"), BinOp::StrictEq, e_str(&function_key)),
                stmts,
                vec![],
                None,
            ));
        }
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
    // php gives every class using a trait its own copy of the trait method's statics, so a trait
    // method's initialisers are listed once per using class.
    let mut traits: std::collections::HashMap<String, (&[crate::parser::ast::ClassMethod], &[crate::parser::ast::TraitUse])> =
        std::collections::HashMap::new();
    for stmt in &program {
        if let StmtKind::TraitDecl { name, methods, trait_uses, generics: None, .. } = &stmt.kind {
            traits.insert(name.trim_start_matches('\\').to_ascii_lowercase(), (methods, trait_uses));
        }
    }
    fn trait_methods<'a>(
        uses: &[crate::parser::ast::TraitUse],
        traits: &std::collections::HashMap<String, (&'a [crate::parser::ast::ClassMethod], &'a [crate::parser::ast::TraitUse])>,
        seen: &mut Vec<String>,
        out: &mut Vec<&'a crate::parser::ast::ClassMethod>,
    ) {
        for trait_use in uses {
            for trait_name in &trait_use.trait_names {
                let key = trait_name.as_canonical().trim_start_matches('\\').to_ascii_lowercase();
                let Some((methods, nested)) = traits.get(&key) else { continue };
                if seen.contains(&key) {
                    continue;
                }
                seen.push(key);
                out.extend(methods.iter());
                trait_methods(nested, traits, seen, out);
            }
        }
    }
    for stmt in &program {
        match &stmt.kind {
            StmtKind::FunctionDecl { name, body, type_params, .. } if type_params.is_empty() => {
                collect(name.clone(), None, body);
            }
            StmtKind::ClassDecl { name, methods, trait_uses, generics: None, .. } => {
                for method in methods {
                    if method.has_body && method.type_params.is_empty() {
                        collect(format!("{name}::{}", method.name), None, &method.body);
                    }
                }
                let mut supplied = Vec::new();
                trait_methods(trait_uses, &traits, &mut Vec::new(), &mut supplied);
                for method in supplied {
                    if method.has_body && method.type_params.is_empty() {
                        collect(format!("{name}::{}", method.name), Some(name), &method.body);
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
    reference_branches.push(s_return(crate::synthetic_class::e_null()));
    program.push(
        function(STATIC_HIDDEN_FUNCTION)
            .param("__k", crate::parser::ast::TypeExpr::Str)
            .param("__v", crate::parser::ast::TypeExpr::Str)
            .returns(t_mixed())
            .body(reference_branches)
            .build(),
    );
    hidden_branches.push(s_return(crate::synthetic_class::e_array(Vec::new())));
    program.push(
        function(STATIC_REF_FUNCTION)
            .param("__k", crate::parser::ast::TypeExpr::Str)
            .returns(crate::synthetic_class::t_array())
            .body(hidden_branches)
            .build(),
    );
    program
}

/// The `(hidden global, local name, source expression)` of every static the rewrite in
/// `static_ref_capture` turned into `global $hidden; $local = &<source>;`.
fn hidden_statics(body: &[Stmt], out: &mut Vec<(String, String, Expr)>) {
    for stmt in body {
        match &stmt.kind {
            StmtKind::Synthetic(inner) => {
                if let [Stmt { kind: StmtKind::Global { vars }, .. }, Stmt {
                    kind: StmtKind::RefAssign { target, source },
                    ..
                }] = inner.as_slice()
                {
                    if let Some(global) = vars.first().filter(|v| v.starts_with("__elephc_static_")) {
                        out.push((global.clone(), target.clone(), source.clone()));
                        continue;
                    }
                }
                hidden_statics(inner, out);
            }
            StmtKind::StaticVar { name, init } => {
                out.push((String::new(), name.clone(), init.clone()));
            }
            StmtKind::If { then_body, elseif_clauses, else_body, .. } => {
                hidden_statics(then_body, out);
                for (_, body) in elseif_clauses {
                    hidden_statics(body, out);
                }
                if let Some(body) = else_body {
                    hidden_statics(body, out);
                }
            }
            StmtKind::While { body, .. }
            | StmtKind::DoWhile { body, .. }
            | StmtKind::For { body, .. }
            | StmtKind::Foreach { body, .. } => hidden_statics(body, out),
            _ => {}
        }
    }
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

/// Calls `visit` on every statement list nested in `stmt` (branches, loop and `try` bodies) but
/// not on closures or classes declared inside it: a `static` there belongs to another function.
fn for_each_nested_body(stmt: &mut Stmt, visit: &mut dyn FnMut(&mut Vec<Stmt>)) {
    match &mut stmt.kind {
        StmtKind::If { then_body, elseif_clauses, else_body, .. } => {
            visit(then_body);
            for (_, body) in elseif_clauses {
                visit(body);
            }
            if let Some(body) = else_body {
                visit(body);
            }
        }
        StmtKind::IfDef { then_body, else_body, .. } => {
            visit(then_body);
            if let Some(body) = else_body {
                visit(body);
            }
        }
        StmtKind::While { body, .. }
        | StmtKind::DoWhile { body, .. }
        | StmtKind::For { body, .. }
        | StmtKind::Foreach { body, .. }
        | StmtKind::Synthetic(body) => visit(body),
        StmtKind::Switch { cases, default, .. } => {
            for (_, body) in cases {
                visit(body);
            }
            if let Some(body) = default {
                visit(body);
            }
        }
        StmtKind::Try { try_body, catches, finally_body } => {
            visit(try_body);
            for catch in catches {
                visit(&mut catch.body);
            }
            if let Some(body) = finally_body {
                visit(body);
            }
        }
        _ => {}
    }
}

/// Every `static` declaration of a closure body, at any statement depth, first of each name.
fn collect_closure_statics(body: &[Stmt], out: &mut Vec<(String, Expr, bool)>) {
    for stmt in body {
        if let StmtKind::StaticVar { name, init } = &stmt.kind {
            if !out.iter().any(|(seen, _, _)| seen == name) {
                out.push((name.clone(), init.clone(), is_constant_initializer(init)));
            }
            continue;
        }
        // The walker needs `&mut`; a clone of one statement keeps this reader `&`-only.
        let mut copy = stmt.clone();
        for_each_nested_body(&mut copy, &mut |inner| collect_closure_statics(inner, out));
    }
}

/// Turns each `static` statement of `body`, at any depth, into the rebinding of its local to the
/// hidden cell; a lazily initialised one first runs its initializer, once per closure object.
fn rebind_closure_statics(body: &mut Vec<Stmt>, span: crate::span::Span) {
    use crate::synthetic_class::{e_assign, e_bool, e_not, e_var, s_assign, s_expr, s_if};
    let cell = |name: &str| format!("{CLOSURE_STATIC_PREFIX}{name}");
    let flag = |name: &str| format!("{CLOSURE_STATIC_FLAG_PREFIX}{name}");
    let old_body = std::mem::take(body);
    for mut stmt in old_body {
        let StmtKind::StaticVar { name, init } = &stmt.kind else {
            for_each_nested_body(&mut stmt, &mut |inner| rebind_closure_statics(inner, span));
            body.push(stmt);
            continue;
        };
        if !is_constant_initializer(init) {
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
}

/// Wraps one closure expression whose body declares `static` variables.
fn wrap_closure(expr: &mut Expr) -> Option<Expr> {
    use crate::synthetic_class::{e_assign, e_bool, e_not, e_null, e_var, s_assign, s_if, s_expr};
    let ExprKind::Closure { body, is_arrow: false, capture_refs, .. } = &expr.kind else {
        return None;
    };
    if capture_refs.iter().any(|name| name.starts_with(CLOSURE_STATIC_PREFIX)) {
        return None;
    }
    // (name, initializer, constant?)
    let mut statics: Vec<(String, Expr, bool)> = Vec::new();
    collect_closure_statics(body, &mut statics);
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
    rebind_closure_statics(body, span);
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
