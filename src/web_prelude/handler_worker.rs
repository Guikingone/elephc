//! Purpose:
//! Lets an unmodified symfony/runtime front controller hand its runner to the application worker:
//! `exit($runtime->getRunner($app)->run())` registers the runner as the request handler during the
//! bootstrap instead of serving one request, and every later request calls that runner's `run()`.
//!
//! Called from:
//! - `crate::pipeline::compile()` (injection before name resolution, interception before
//!   `super::application::wrap_bootstrap()`).
//! - `super::application::wrap_bootstrap()` swaps its tail for the commit function declared here.
//!
//! Key details:
//! - Everything is built as AST with the synthetic-class builders; nothing is parsed.
//! - The interception is a prologue of each `run()` of a class implementing
//!   `Symfony\Component\Runtime\RunnerInterface`: in bootstrap phase 0 it registers the runner as
//!   the `Elephc\Web\WorkerApplication` and returns 0. Outside the bootstrap `run()` runs normally.
//! - The registration commits the bootstrap right away, so the `exit(0)` that follows `run()`
//!   (which skips the rest of the bootstrap) leaves a committed worker behind.
//! - Programs that neither declare nor name `RunnerInterface` receive no declaration and no
//!   rewrite; the request lifecycle never reaches this module.

use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};
use crate::parser::ast::visit::{walk_nodes, walk_nodes_mut, Node, NodeMut};
use crate::parser::ast::{BinOp, ExprKind, Program, Stmt, StmtKind};
use crate::synthetic_class::{
    class, e_array, e_binop, e_bool, e_call, e_int, e_method_call, e_new, e_not, e_static_call,
    e_str, e_this, e_this_prop, e_var, function, internal_declarations, method, s_array_assign,
    s_assign, s_expr, s_foreach, s_if, s_namespace, s_prop_assign, s_return, s_try, t_array,
    t_bool, t_class,
};

/// Canonical (lower-case) name of symfony/runtime's runner interface.
const RUNNER_INTERFACE: &str = "symfony\\component\\runtime\\runnerinterface";

/// Spelling used in the injected declarations.
const RUNNER_INTERFACE_FQ: &str = "\\Symfony\\Component\\Runtime\\RunnerInterface";

/// Global function every `run()` prologue calls.
pub(crate) const INTERCEPT: &str = "__elephc_web_runner_intercept";

/// Global function committing the bootstrap exactly once, from the interception or the tail.
pub(crate) const COMMIT: &str = "__elephc_web_runner_commit";

/// Compares a spelled name with `RunnerInterface`, ignoring case and a leading separator.
fn is_runner_interface(name: &str) -> bool {
    name.trim_start_matches('\\').eq_ignore_ascii_case(RUNNER_INTERFACE)
}

/// Returns whether `program` declares or names `RunnerInterface` (declaration or string literal).
pub(crate) fn program_uses_runner_interface(program: &[Stmt]) -> bool {
    let mut found = false;
    walk_nodes(program, &mut |node| match node {
        Node::Stmt(stmt) => match &stmt.kind {
            StmtKind::InterfaceDecl { name, .. } => found |= is_runner_interface(name),
            StmtKind::NamespaceBlock { name: Some(ns), body } => {
                found |= body.iter().any(|inner| matches!(&inner.kind,
                    StmtKind::InterfaceDecl { name, .. }
                        if is_runner_interface(&format!("{}\\{}", ns.as_str(), name))));
            }
            _ => {}
        },
        Node::Expr(expr) => {
            if let ExprKind::StringLiteral(text) = &expr.kind {
                found |= is_runner_interface(text);
            }
        }
    });
    // A flat `namespace X;` declaration scopes the statements after it.
    found || declared_after_namespace_statement(program)
}

/// Finds `namespace Symfony\Component\Runtime; interface RunnerInterface {}`.
fn declared_after_namespace_statement(program: &[Stmt]) -> bool {
    let mut namespace = String::new();
    program.iter().any(|stmt| match &stmt.kind {
        StmtKind::NamespaceDecl { name } => {
            namespace = name.as_ref().map_or(String::new(), |name| name.as_str().to_string());
            false
        }
        StmtKind::InterfaceDecl { name, .. } if !namespace.is_empty() => {
            is_runner_interface(&format!("{namespace}\\{name}"))
        }
        _ => false,
    })
}

/// Appends the interception declarations (hoistable) to `program`.
pub(crate) fn inject(mut program: Program) -> Program {
    // The request prelude's environment snapshot exists only when requests observe `$_ENV`.
    let snapshot = super::application::declares_function(&program, super::application::ENV_SNAPSHOT);
    program.extend(declarations(snapshot));
    program
}

/// Builds the worker application wrapper, the interception and the commit functions.
pub(crate) fn declarations(env_snapshot: bool) -> Program {
    internal_declarations(|| {
        vec![
            s_namespace("Elephc\\Web", vec![application_class()]),
            intercept_function(),
            commit_function(env_snapshot),
        ]
    })
}

/// `Elephc\Web\RunnerApplication`: serves each request by running the retained runner.
fn application_class() -> Stmt {
    class("RunnerApplication")
        .final_()
        .implements("\\Elephc\\Web\\WorkerApplication")
        .private_prop("runner", t_class(RUNNER_INTERFACE_FQ), None)
        .private_prop("bootServer", t_array(), Some(e_array(vec![])))
        .private_prop("bootEnv", t_array(), Some(e_array(vec![])))
        .method(
            // The boot-time `$_SERVER` (without HTTP_ keys) and `$_ENV`, which symfony/runtime's
            // Dotenv loading wrote there, are kept for every request.
            method("__construct")
                .param("runner", t_class(RUNNER_INTERFACE_FQ))
                .body(vec![
                    s_prop_assign(e_this(), "runner", e_var("runner")),
                    s_assign("server", e_array(vec![])),
                    s_foreach(
                        e_var("_SERVER"),
                        Some("key"),
                        "value",
                        vec![s_if(
                            e_not(e_call("\\str_starts_with", vec![e_var("key"), e_str("HTTP_")])),
                            vec![s_array_assign("server", e_var("key"), e_var("value"))],
                            vec![],
                            None,
                        )],
                    ),
                    s_prop_assign(e_this(), "bootServer", e_var("server")),
                    s_prop_assign(e_this(), "bootEnv", e_var("_ENV")),
                ]),
        )
        .method(
            method("handle")
                .param("request", t_class("\\Elephc\\Web\\Request"))
                .returns(t_class("void"))
                .body(vec![
                    // The rule symfony/runtime's own long-running runner applies per request.
                    s_assign("_SERVER", e_binop(e_var("_SERVER"), BinOp::Add, e_this_prop("bootServer"))),
                    s_assign("_ENV", e_binop(e_var("_ENV"), BinOp::Add, e_this_prop("bootEnv"))),
                    s_expr(e_method_call(e_this_prop("runner"), "run", vec![])),
                ]),
        )
        .method(method("shutdown").returns(t_class("void")).body(vec![]))
        .build()
}

/// `__elephc_web_runner_intercept($runner): bool`: registers the runner during the bootstrap.
fn intercept_function() -> Stmt {
    function(INTERCEPT)
        .param("runner", t_class(RUNNER_INTERFACE_FQ))
        .returns(t_bool())
        .body(vec![
            s_if(
                crate::synthetic_class::e_binop(
                    e_call("\\elephc_web_application_phase", vec![]),
                    crate::parser::ast::BinOp::StrictNotEq,
                    e_int(0),
                ),
                vec![s_return(e_bool(false))],
                vec![],
                None,
            ),
            s_try(
                vec![s_expr(e_static_call(
                    "\\Elephc\\Web\\Worker",
                    "register",
                    vec![e_new("\\Elephc\\Web\\RunnerApplication", vec![e_var("runner")])],
                ))],
                vec![(vec!["\\LogicException"], Some("registration_error"), vec![s_return(e_bool(false))])],
                None,
            ),
            s_expr(e_call(&format!("\\{COMMIT}"), vec![])),
            s_return(e_bool(true)),
        ])
        .build()
}

/// `__elephc_web_runner_commit()`: the bootstrap's closing statements, run at most once.
fn commit_function(env_snapshot: bool) -> Stmt {
    let mut capture = Vec::new();
    if env_snapshot {
        // The template is the process environment, not whatever the entry wrote into `$_ENV`.
        capture.push(s_assign("_ENV", e_call(&format!("\\{}", super::application::ENV_SNAPSHOT), vec![])));
    }
    capture.push(s_expr(e_call("\\elephc_web_env_capture", vec![])));
    let mut body = vec![
            s_if(
                crate::synthetic_class::e_binop(
                    e_call("\\elephc_web_application_phase", vec![]),
                    crate::parser::ast::BinOp::StrictNotEq,
                    e_int(0),
                ),
                vec![crate::synthetic_class::s_return_void()],
                vec![],
                None,
            ),
            s_expr(e_call("\\elephc_web_application_commit_bootstrap", vec![])),
            s_expr(e_static_call("\\Elephc\\Web\\Worker", "completeBootstrap", vec![])),
            s_expr(e_call("\\elephc_web_application_cache_roots", vec![])),
        ];
    body.extend(capture);
    function(COMMIT).returns(t_class("void")).body(body).build()
}

/// Returns whether the flattened program carries the interception declarations.
pub(crate) fn is_injected(program: &[Stmt]) -> bool {
    program.iter().any(|stmt| match &stmt.kind {
        StmtKind::FunctionDecl { name, .. } => name == INTERCEPT,
        StmtKind::Synthetic(stmts) => is_injected(stmts),
        _ => false,
    })
}

/// Prepends the interception prologue to every `run()` of a `RunnerInterface` implementor.
///
/// Runs on the name-resolved program, where every name is canonical. Does nothing unless the
/// interception declarations were injected.
pub(crate) fn intercept_runs(mut program: Program) -> Program {
    if !is_injected(&program) {
        return program;
    }
    // Parents and interfaces per lower-cased declaration, then the transitive implementors.
    let mut parents: HashMap<String, Vec<String>> = HashMap::default();
    walk_nodes(&program, &mut |node| {
        if let Node::Stmt(stmt) = node {
            match &stmt.kind {
                StmtKind::ClassDecl { name, extends, implements, .. } => {
                    let mut edges: Vec<String> = implements.iter().map(key).collect();
                    edges.extend(extends.iter().map(key));
                    parents.insert(name.trim_start_matches('\\').to_ascii_lowercase(), edges);
                }
                StmtKind::InterfaceDecl { name, extends, .. } => {
                    parents.insert(
                        name.trim_start_matches('\\').to_ascii_lowercase(),
                        extends.iter().map(key).collect(),
                    );
                }
                _ => {}
            }
        }
    });
    let mut memo: HashSet<String> = HashSet::default();
    let names: Vec<String> = parents.keys().cloned().collect();
    for name in names {
        if reaches_runner(&name, &parents, &mut Vec::new()) {
            memo.insert(name);
        }
    }
    walk_nodes_mut(&mut program, &mut |node| {
        let NodeMut::Stmt(stmt) = node else { return };
        let StmtKind::ClassDecl { name, methods, .. } = &mut stmt.kind else { return };
        if !memo.contains(&name.trim_start_matches('\\').to_ascii_lowercase()) {
            return;
        }
        for method in methods.iter_mut() {
            if method.name.eq_ignore_ascii_case("run")
                && !method.is_static
                && !method.is_abstract
                && method.has_body
            {
                let prologue = s_if(
                    e_call(INTERCEPT, vec![e_this()]),
                    vec![s_return(e_int(0))],
                    vec![],
                    None,
                );
                method.body.insert(0, prologue);
            }
        }
    });
    program
}

/// Lower-cased canonical key of a resolved name.
fn key(name: &crate::names::Name) -> String {
    name.as_str().trim_start_matches('\\').to_ascii_lowercase()
}

/// Whether `name` is, or inherits from, `RunnerInterface` (cycle-safe).
fn reaches_runner(name: &str, parents: &HashMap<String, Vec<String>>, seen: &mut Vec<String>) -> bool {
    if name == RUNNER_INTERFACE {
        return true;
    }
    if seen.iter().any(|visited| visited == name) {
        return false;
    }
    seen.push(name.to_string());
    parents
        .get(name)
        .is_some_and(|edges| edges.iter().any(|edge| reaches_runner(edge, parents, seen)))
}

#[cfg(test)]
mod tests;
