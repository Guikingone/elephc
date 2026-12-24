//! Purpose:
//! Lets an application worker serve its requests through a DECLARED handler: the build config
//! (`--web-handler Class::method`, or `[web] handler` in `elephc.toml`) names a method, a call to
//! it during the bootstrap is recorded instead of executed, the receiver is retained as the
//! worker application, and every later request replays the method on that receiver.
//!
//! Called from:
//! - `crate::pipeline::compile()` (injection before name resolution, interception before
//!   `super::application::wrap_bootstrap()`), only when a handler is declared.
//! - `super::application::wrap_bootstrap()` swaps its tail for the commit function declared here.
//!
//! Key details:
//! - Everything is built as AST with the synthetic-class builders; nothing is parsed.
//! - The compiler knows no framework or client interface: `Class` may be a class or an interface,
//!   and the method named on it is intercepted in that class and in every class that extends or
//!   implements it, directly or transitively.
//! - The interception is a prologue of each such method: in bootstrap phase 0 it registers the
//!   receiver as the `Elephc\Web\WorkerApplication` and returns 0. Outside the bootstrap the
//!   method runs normally.
//! - The registration commits the bootstrap right away, so an `exit(0)` that follows the call
//!   (which skips the rest of the bootstrap) leaves a committed worker behind.
//! - Without a declared handler this module is never reached and nothing is added.

use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};
use crate::parser::ast::visit::{walk_nodes, walk_nodes_mut, Node, NodeMut};
use crate::parser::ast::{BinOp, Program, Stmt, StmtKind};
use crate::synthetic_class::{
    class, e_array, e_binop, e_bool, e_call, e_index, e_int, e_method_call, e_new, e_null, e_not, e_static_call,
    e_str, e_this, e_this_prop, e_var, function, internal_declarations, method, s_array_assign,
    s_assign, s_expr, s_foreach, s_if, s_namespace, s_prop_assign, s_return, s_try, t_array,
    t_bool, t_class, t_nullable,
};

/// The declared handler: a class (or interface) name and the method replayed per request.
pub(crate) struct HandlerSpec {
    /// Declared class or interface, without a leading separator, as spelled in the config.
    class: String,
    /// Method name as spelled in the config; matched case-insensitively.
    method: String,
}

impl HandlerSpec {
    /// Splits an already validated `Class::method` spelling (`cli::validate_web_handler`).
    pub(crate) fn parse(value: &str) -> Self {
        let (class, method) = value.split_once("::").expect("validated Class::method handler");
        HandlerSpec { class: class.trim_start_matches('\\').to_string(), method: method.to_string() }
    }

    /// Lower-case canonical class key compared against resolved declaration names.
    fn class_key(&self) -> String {
        self.class.to_ascii_lowercase()
    }

    /// Fully qualified spelling used in injected type declarations.
    fn class_fq(&self) -> String {
        format!("\\{}", self.class)
    }
}

/// Global function every intercepted method's prologue calls.
pub(crate) const INTERCEPT: &str = "__elephc_web_handler_intercept";

/// Global function committing the bootstrap exactly once, from the interception or the tail.
pub(crate) const COMMIT: &str = "__elephc_web_handler_commit";

/// Appends the interception declarations (hoistable) to `program`.
pub(crate) fn inject(mut program: Program, spec: &HandlerSpec) -> Program {
    // The request prelude's environment snapshot exists only when requests observe `$_ENV`.
    let snapshot = super::application::requests_observe_environment(&program);
    program.extend(declarations(snapshot, spec));
    program
}

/// Builds the worker application wrapper, the interception and the commit functions.
pub(crate) fn declarations(env_snapshot: bool, spec: &HandlerSpec) -> Program {
    internal_declarations(|| {
        vec![
            s_namespace("Elephc\\Web", vec![application_class(spec)]),
            intercept_function(spec),
            rebuild_stub(spec),
            commit_function(env_snapshot),
        ]
    })
}

/// `Elephc\Web\HandlerApplication`: serves each request by replaying the retained receiver's method.
fn application_class(spec: &HandlerSpec) -> Stmt {
    let env_enabled = crate::superglobals::env_in_variables_order(&crate::codegen_support::ini_overrides());
    let boot_env = if env_enabled {
        e_binop(e_var("environment"), BinOp::Add, e_var("_ENV"))
    } else {
        e_var("_ENV")
    };
    class("HandlerApplication")
        .final_()
        .implements("\\Elephc\\Web\\WorkerApplication")
        .private_prop("handler", t_class(&spec.class_fq()), None)
        .private_prop("serverEnv", t_array(), Some(e_array(vec![])))
        .private_prop("bootServer", t_array(), Some(e_array(vec![])))
        .private_prop("bootEnv", t_array(), Some(e_array(vec![])))
        .method(
            // The boot-time `$_SERVER` (without HTTP_ keys) is split into the environment's
            // entries and the entry's own additions, and `$_ENV` is merged once with the
            // process environment: every request then shares these arrays copy-on-write.
            method("__construct")
                .param("handler", t_class(&spec.class_fq()))
                .body(vec![
                    s_prop_assign(e_this(), "handler", e_var("handler")),
                    s_assign("environment", e_call("\\getenv", vec![])),
                    s_assign("serverEnv", e_array(vec![])),
                    s_assign("server", e_array(vec![])),
                    s_foreach(
                        e_var("_SERVER"),
                        Some("key"),
                        "value",
                        vec![s_if(
                            e_not(e_call("\\str_starts_with", vec![e_var("key"), e_str("HTTP_")])),
                            vec![s_if(
                                e_call("isset", vec![e_index(e_var("environment"), e_var("key"))]),
                                vec![s_array_assign("serverEnv", e_var("key"), e_var("value"))],
                                vec![],
                                Some(vec![s_array_assign("server", e_var("key"), e_var("value"))]),
                            )],
                            vec![],
                            None,
                        )],
                    ),
                    s_prop_assign(e_this(), "serverEnv", e_var("serverEnv")),
                    s_prop_assign(e_this(), "bootServer", e_var("server")),
                    // The request's `$_ENV` is the process environment, with the entry's
                    // own values only where the environment has no entry of that name.
                    s_prop_assign(e_this(), "bootEnv", boot_env),
                ]),
        )
        .method(
            method("handle")
                .param("request", t_class("\\Elephc\\Web\\Request"))
                .returns(t_class("void"))
                .body(vec![
                    // php-fpm's order: the environment, the request keys (which win), then
                    // the boot-time additions.
                    s_assign(
                        "_SERVER",
                        e_binop(
                            e_call("\\array_replace", vec![e_this_prop("serverEnv"), e_var("_SERVER")]),
                            BinOp::Add,
                            e_this_prop("bootServer"),
                        ),
                    ),
                    // Boot-time `$_ENV` is one shared template, not rebuilt per request.
                    s_assign("_ENV", e_this_prop("bootEnv")),
                    // A handler built from request input is rebuilt for this request (see
                    // `super::handler_sites`); otherwise the retained receiver serves it.
                    s_assign(
                        "handler",
                        e_call(
                            &format!("\\{}", super::handler_sites::REBUILD),
                            vec![e_call("\\get_class", vec![e_this_prop("handler")])],
                        ),
                    ),
                    s_if(
                        e_binop(e_var("handler"), BinOp::StrictEq, e_null()),
                        vec![s_assign("handler", e_this_prop("handler"))],
                        vec![],
                        None,
                    ),
                    s_expr(e_method_call(e_var("handler"), &spec.method, vec![])),
                ]),
        )
        .method(method("shutdown").returns(t_class("void")).body(vec![]))
        .build()
}

/// `__elephc_web_site_rebuild($class): ?Handler`: null until `handler_sites` fills in the sites.
fn rebuild_stub(spec: &HandlerSpec) -> Stmt {
    function(super::handler_sites::REBUILD)
        .param("class", crate::parser::ast::TypeExpr::Str)
        .returns(t_nullable(t_class(&spec.class_fq())))
        .body(vec![s_return(e_null())])
        .build()
}

/// `__elephc_web_handler_intercept($handler): bool`: registers the receiver during the bootstrap.
fn intercept_function(spec: &HandlerSpec) -> Stmt {
    function(INTERCEPT)
        .param("handler", t_class(&spec.class_fq()))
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
                    vec![e_new("\\Elephc\\Web\\HandlerApplication", vec![e_var("handler")])],
                ))],
                vec![(vec!["\\LogicException"], Some("registration_error"), vec![s_return(e_bool(false))])],
                None,
            ),
            s_expr(e_call(&format!("\\{COMMIT}"), vec![])),
            s_return(e_bool(true)),
        ])
        .build()
}

/// `__elephc_web_handler_commit()`: the bootstrap's closing statements, run at most once.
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

/// Prepends the interception prologue to the declared method of the declared class and of every
/// class that extends or implements it.
///
/// Runs on the name-resolved program, where every name is canonical. Does nothing unless the
/// interception declarations were injected.
pub(crate) fn intercept_calls(
    mut program: Program,
    spec: &HandlerSpec,
) -> Result<Program, crate::errors::CompileError> {
    if !is_injected(&program) {
        return Ok(program);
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
        if reaches_target(&name, &spec.class_key(), &parents, &mut Vec::new()) {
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
            if method.name.eq_ignore_ascii_case(&spec.method)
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
    // Constructor arguments that read the request are rebuilt per request.
    let sites = super::handler_sites::rewrite(&mut program, &memo)?;
    if !sites.is_empty() {
        let (declarations, body) = super::handler_sites::support(&sites, &spec.class_fq());
        walk_nodes_mut(&mut program, &mut |node| {
            if let NodeMut::Stmt(stmt) = node {
                if let StmtKind::FunctionDecl { name, body: stub, .. } = &mut stmt.kind {
                    if name == super::handler_sites::REBUILD {
                        *stub = body.clone();
                    }
                }
            }
        });
        program.extend(declarations);
    }
    Ok(program)
}

/// Lower-cased canonical key of a resolved name.
fn key(name: &crate::names::Name) -> String {
    name.as_str().trim_start_matches('\\').to_ascii_lowercase()
}

/// Whether `name` is, or inherits from, the declared class `target` (cycle-safe).
fn reaches_target(name: &str, target: &str, parents: &HashMap<String, Vec<String>>, seen: &mut Vec<String>) -> bool {
    if name == target {
        return true;
    }
    if seen.iter().any(|visited| visited == name) {
        return false;
    }
    seen.push(name.to_string());
    parents
        .get(name)
        .is_some_and(|edges| edges.iter().any(|edge| reaches_target(edge, target, parents, seen)))
}

#[cfg(test)]
mod tests;
