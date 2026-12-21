//! Purpose:
//! Makes a declared handler that captures request input in its constructor serve each request
//! its own: the `new Handler(...)` sites of the program are rewritten so the arguments that
//! depend on the request are re-evaluated per request, while the request-independent ones keep
//! the value the bootstrap computed.
//!
//! Called from:
//! - `super::handler_worker::intercept_calls()` once the handler's implementors are known.
//!
//! Key details:
//! - A site is `new C(a, b, c)` where `C` is the declared handler class or one of its
//!   implementors. Each argument is classified by `super::request_dependence`: a plain variable
//!   assigned exactly once in its scope is classified by that assignment's value; a parameter
//!   or a variable assigned several times keeps its bootstrap value.
//! - A site with no request-dependent argument is left untouched (the retained receiver is
//!   reused, as before). A site with named or spread arguments is left untouched too.
//! - A rewritten site becomes `new C(...__elephc_web_site_N([pos => kept...], fn() => [pos =>
//!   request-dependent expressions]))`. The generated function records the kept values and the
//!   closure; `__elephc_web_site_rebuild($class)` builds a fresh `C` from them for every request.
//! - Nothing here names a framework: the rule is derived from the parsed program alone.

use super::request_dependence::DependenceIndex;
use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};
use crate::parser::ast::visit::{walk_nodes, walk_nodes_mut, Node, NodeMut};
use crate::parser::ast::{Expr, ExprKind, Program, Stmt, StmtKind};
use crate::synthetic_class::{
    class, closure, e_array, e_array_assoc, e_call, e_closure_call, e_expr_call, e_instance_of, e_int, e_new_fq,
    e_null, e_spread, e_static_prop, e_str, e_var, function, s_array_assign, s_assign, s_expr, s_foreach, s_if,
    s_return, s_static_prop_assign, t_array, t_class, t_nullable,
};

/// Global function a site calls to record its values and obtain the constructor arguments.
fn site_function(index: usize) -> String {
    format!("__elephc_web_site_{index}")
}

/// Name of the global function building a fresh handler for a class from its recorded site.
pub(crate) const REBUILD: &str = "__elephc_web_site_rebuild";

/// Class holding each site's recorded values.
const SITES_CLASS: &str = "\\Elephc\\Web\\HandlerSites";

/// One rewritten construction site.
pub(crate) struct Site {
    /// Lower-cased class constructed at the site.
    class_key: String,
    /// Class name as spelled by the resolved program, with a leading separator.
    class_fq: String,
}

/// Rewrites every eligible construction site of `program` and returns the declarations that
/// support them (empty when no site qualified). `members` holds the lower-cased handler class
/// and every class implementing or extending it.
pub(crate) fn rewrite(program: &mut Program, members: &HashSet<String>) -> Vec<Site> {
    let snapshot = program.clone();
    let index = DependenceIndex::new(&snapshot);
    let mut sites: Vec<Site> = Vec::new();
    walk_nodes_mut(program, &mut |node| {
        let NodeMut::Stmt(stmt) = node else { return };
        match &mut stmt.kind {
            StmtKind::FunctionDecl { body, params, .. } => {
                let names: Vec<String> = params.iter().map(|param| param.0.clone()).collect();
                rewrite_scope(body.as_mut_slice(), &names, members, &index, &mut sites);
            }
            StmtKind::ClassDecl { methods, .. } => {
                for method in methods.iter_mut() {
                    let names: Vec<String> = method.params.iter().map(|param| param.0.clone()).collect();
                    rewrite_scope(method.body.as_mut_slice(), &names, members, &index, &mut sites);
                }
            }
            _ => {}
        }
    });
    // The entry script's own top-level statements (declarations were handled above).
    for stmt in program.iter_mut() {
        if is_declaration(stmt) {
            continue;
        }
        rewrite_scope(std::slice::from_mut(stmt), &[], members, &index, &mut sites);
    }
    sites
}

/// Whether `stmt` declares a function or a type (its body is its own scope).
fn is_declaration(stmt: &Stmt) -> bool {
    matches!(
        stmt.kind,
        StmtKind::FunctionDecl { .. }
            | StmtKind::ClassDecl { .. }
            | StmtKind::InterfaceDecl { .. }
            | StmtKind::EnumDecl { .. }
            | StmtKind::TraitDecl { .. }
    )
}

/// Rewrites the eligible `new` sites found in one scope's statements.
fn rewrite_scope(
    scope: &mut [Stmt],
    parameters: &[String],
    members: &HashSet<String>,
    index: &DependenceIndex<'_>,
    sites: &mut Vec<Site>,
) {
    // Variables assigned exactly once in the scope, with that assignment's value.
    let mut assignments: HashMap<String, Vec<Expr>> = HashMap::default();
    walk_nodes(scope, &mut |node| {
        if let Node::Stmt(stmt) = node {
            if let StmtKind::Assign { name, value } = &stmt.kind {
                assignments.entry(name.clone()).or_default().push(value.clone());
            }
        }
    });
    {
        walk_nodes_mut(scope, &mut |node| {
            let NodeMut::Expr(expr) = node else { return };
            let ExprKind::NewObject { class_name, args } = &mut expr.kind else { return };
            let class_key = class_name.as_str().trim_start_matches('\\').to_ascii_lowercase();
            if !members.contains(&class_key) || args.is_empty() {
                return;
            }
            if args.iter().any(|arg| matches!(arg.kind, ExprKind::Spread(_) | ExprKind::NamedArg { .. })) {
                return;
            }
            let mut kept: Vec<(Expr, Expr)> = Vec::new();
            let mut dependent: Vec<(Expr, Expr)> = Vec::new();
            for (position, arg) in args.iter().enumerate() {
                let value = traced_value(arg, parameters, &assignments);
                if index.expr_depends(&value) {
                    dependent.push((e_int(position as i64), value));
                } else {
                    kept.push((e_int(position as i64), arg.clone()));
                }
            }
            if dependent.is_empty() {
                return;
            }
            let number = sites.len();
            let mut closure_builder = closure();
            let mut captured: Vec<String> = Vec::new();
            for (_, value) in &dependent {
                collect_free_variables(value, &mut captured);
            }
            for name in &captured {
                closure_builder = closure_builder.captures(name);
            }
            let factory = closure_builder.body(vec![s_return(e_array_assoc(dependent))]).build();
            let call = e_call(&format!("\\{}", site_function(number)), vec![if kept.is_empty() { e_array(vec![]) } else { e_array_assoc(kept) }, factory]);
            *args = vec![e_spread(call)];
            sites.push(Site { class_key, class_fq: format!("\\{}", class_name.as_str().trim_start_matches('\\')) });
        });
    }
}

/// The expression a constructor argument stands for: a plain variable assigned exactly once in
/// the scope (and not a parameter) stands for that assignment's value.
fn traced_value(arg: &Expr, parameters: &[String], assignments: &HashMap<String, Vec<Expr>>) -> Expr {
    if let ExprKind::Variable(name) = &arg.kind {
        if !parameters.contains(name) {
            if let Some(values) = assignments.get(name) {
                if values.len() == 1 {
                    return values[0].clone();
                }
            }
        }
    }
    arg.clone()
}

/// Appends to `names` every local variable `expr` reads (never `$this` or a superglobal).
fn collect_free_variables(expr: &Expr, names: &mut Vec<String>) {
    let statement = Stmt::new(StmtKind::ExprStmt(expr.clone()), expr.span);
    walk_nodes(std::slice::from_ref(&statement), &mut |node| {
        if let Node::Expr(inner) = node {
            if let ExprKind::Variable(name) = &inner.kind {
                if name != "this" && !crate::superglobals::is_superglobal(name) && !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
    });
}

/// Builds the support declarations for `sites` and the body of the rebuild function.
pub(crate) fn support(sites: &[Site], handler_class: &str) -> (Vec<Stmt>, Vec<Stmt>) {
    let mut sites_class = class("Elephc\\Web\\HandlerSites").final_();
    let mut declarations = Vec::new();
    let mut rebuild_body: Vec<Stmt> = Vec::new();
    for (number, site) in sites.iter().enumerate() {
        let kept = format!("kept{number}");
        let factory = format!("factory{number}");
        sites_class = sites_class
            .static_prop(&kept, t_array(), Some(crate::synthetic_class::e_array(vec![])))
            .static_prop(&factory, t_nullable(t_class("\\Closure")), Some(e_null()));
        declarations.push(
            function(&site_function(number))
                .param("kept", t_array())
                .param("factory", t_class("\\Closure"))
                .returns(t_array())
                .body(vec![
                    s_static_prop_assign("\\Elephc\\Web\\HandlerSites", &kept, e_var("kept")),
                    s_static_prop_assign("\\Elephc\\Web\\HandlerSites", &factory, e_var("factory")),
                    s_assign("args", e_var("kept")),
                    s_foreach(
                        e_closure_call("factory", vec![]),
                        Some("position"),
                        "value",
                        vec![s_array_assign("args", e_var("position"), e_var("value"))],
                    ),
                    s_expr(e_call("\\ksort", vec![e_var("args")])),
                    s_return(e_var("args")),
                ])
                .build(),
        );
        rebuild_body.push(s_if(
            crate::synthetic_class::e_binop(
                e_call("\\strtolower", vec![e_var("class")]),
                crate::parser::ast::BinOp::StrictEq,
                e_str(&site.class_key),
            ),
            vec![
                s_assign("args", e_static_prop(SITES_CLASS, &kept)),
                s_foreach(
                    e_expr_call(e_static_prop(SITES_CLASS, &factory), vec![]),
                    Some("position"),
                    "value",
                    vec![s_array_assign("args", e_var("position"), e_var("value"))],
                ),
                s_expr(e_call("\\ksort", vec![e_var("args")])),
                s_assign("built", e_new_fq(&site.class_fq, vec![e_spread(e_var("args"))])),
                s_if(
                    e_instance_of(e_var("built"), handler_class),
                    vec![s_return(e_var("built"))],
                    vec![],
                    None,
                ),
            ],
            vec![],
            None,
        ));
    }
    rebuild_body.push(s_return(e_null()));
    let mut all = vec![sites_class.build()];
    all.extend(declarations);
    (all, rebuild_body)
}
