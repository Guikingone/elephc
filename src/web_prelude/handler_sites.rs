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
//!   assigned exactly once in its scope is classified by that assignment's value. A parameter is
//!   classified from the argument every call site passes (any request-derived one makes it
//!   request-dependent); a variable assigned several times is request-dependent if any
//!   assignment is. Those two cannot be re-evaluated at the site, so they fail the build with a
//!   diagnostic naming the site: serving the bootstrap's value silently would be stale data.
//! - A site with no request-dependent argument is left untouched (the retained receiver is
//!   reused, as before). A site with named or spread arguments is left untouched too.
//! - A rewritten site becomes `new C(...__elephc_web_site_N([pos => kept...], fn() => [pos =>
//!   request-dependent expressions]))`. The generated function records the kept values and the
//!   closure; `__elephc_web_site_rebuild($class)` builds a fresh `C` from them for every request.
//! - Nothing here names a framework: the rule is derived from the parsed program alone.

use super::request_dependence::DependenceIndex;
use crate::errors::CompileError;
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

/// The callable whose body a scope is: its callee key (`f:name`, `m:name`, `c:class`) and its
/// parameter names, in order.
struct Owner {
    /// Callee key, as `request_dependence` spells it.
    key: String,
    /// Parameter names in declaration order.
    params: Vec<String>,
}

/// Rewrites every eligible construction site of `program` and returns the declarations that
/// support them (empty when no site qualified). `members` holds the lower-cased handler class
/// and every class implementing or extending it. A site whose request-dependent value cannot be
/// re-evaluated (it reaches the constructor through a parameter or a reassigned variable) is a
/// build error: serving the bootstrap's value silently would be a stale-data bug.
pub(crate) fn rewrite(program: &mut Program, members: &HashSet<String>) -> Result<Vec<Site>, CompileError> {
    let snapshot = program.clone();
    let index = DependenceIndex::new(&snapshot);
    let mut sites: Vec<Site> = Vec::new();
    let mut failure: Option<CompileError> = None;
    walk_nodes_mut(program, &mut |node| {
        let NodeMut::Stmt(stmt) = node else { return };
        match &mut stmt.kind {
            StmtKind::FunctionDecl { name, body, params, .. } => {
                let owner = Owner {
                    key: format!("f:{}", name.trim_start_matches('\\').to_ascii_lowercase()),
                    params: params.iter().map(|param| param.0.clone()).collect(),
                };
                let mut cx = Cx { members, index: &index, snapshot: &snapshot, sites: &mut sites, failure: &mut failure };
                let assignments = scope_assignments(body);
                rewrite_scope(body.as_mut_slice(), Some(&owner), &assignments, &mut cx);
            }
            StmtKind::ClassDecl { name, methods, .. } => {
                for method in methods.iter_mut() {
                    let key = if method.name.eq_ignore_ascii_case("__construct") {
                        format!("c:{}", name.trim_start_matches('\\').to_ascii_lowercase())
                    } else {
                        format!("m:{}", method.name.to_ascii_lowercase())
                    };
                    let owner = Owner { key, params: method.params.iter().map(|param| param.0.clone()).collect() };
                    let mut cx = Cx { members, index: &index, snapshot: &snapshot, sites: &mut sites, failure: &mut failure };
                    let assignments = scope_assignments(&method.body);
                    rewrite_scope(method.body.as_mut_slice(), Some(&owner), &assignments, &mut cx);
                }
            }
            _ => {}
        }
    });
    // The entry script's own top-level statements (declarations were handled above).
    let top_level: Vec<Stmt> = snapshot.iter().filter(|stmt| !is_declaration(stmt)).cloned().collect();
    let assignments = scope_assignments(&top_level);
    for stmt in program.iter_mut() {
        if is_declaration(stmt) {
            continue;
        }
        let mut cx = Cx { members, index: &index, snapshot: &snapshot, sites: &mut sites, failure: &mut failure };
        rewrite_scope(std::slice::from_mut(stmt), None, &assignments, &mut cx);
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(sites),
    }
}

/// What a scope rewrite needs besides its statements.
struct Cx<'a, 'p> {
    /// Lower-cased handler class and implementors.
    members: &'a HashSet<String>,
    /// Request-dependence index of the whole program.
    index: &'a DependenceIndex<'p>,
    /// The program before any rewrite, for the call-site scans.
    snapshot: &'a [Stmt],
    /// Sites rewritten so far.
    sites: &'a mut Vec<Site>,
    /// The first build error found.
    failure: &'a mut Option<CompileError>,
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

/// How a constructor argument is served.
enum Verdict {
    /// Keeps the value the bootstrap computed.
    Kept,
    /// Re-evaluated per request from this expression.
    Dependent(Expr),
    /// Request-dependent, but not re-evaluable here; the message says why.
    Unresolvable(String),
}

/// Collects every `$name = value` of a scope's statements, by variable.
fn scope_assignments(scope: &[Stmt]) -> HashMap<String, Vec<Expr>> {
    let mut assignments: HashMap<String, Vec<Expr>> = HashMap::default();
    walk_nodes(scope, &mut |node| {
        if let Node::Stmt(stmt) = node {
            if let StmtKind::Assign { name, value } = &stmt.kind {
                assignments.entry(name.clone()).or_default().push(value.clone());
            }
        }
    });
    assignments
}

/// Classifies one constructor argument of a site.
fn classify(
    arg: &Expr,
    owner: Option<&Owner>,
    assignments: &HashMap<String, Vec<Expr>>,
    cx: &Cx<'_, '_>,
) -> Verdict {
    if let ExprKind::Variable(name) = &arg.kind {
        if crate::superglobals::is_superglobal(name) || name == "this" {
            return if cx.index.expr_depends(arg) { Verdict::Dependent(arg.clone()) } else { Verdict::Kept };
        }
        if let Some((owner, position)) = owner.and_then(|o| o.params.iter().position(|p| p == name).map(|i| (o, i))) {
            return if callers_pass_request_input(&owner.key, position, cx) {
                Verdict::Unresolvable(format!(
                    "the parameter ${name} receives a value computed from the request at some call site"
                ))
            } else {
                Verdict::Kept
            };
        }
        return match assignments.get(name).map(Vec::as_slice) {
            Some([value]) => {
                if cx.index.expr_depends(value) { Verdict::Dependent(value.clone()) } else { Verdict::Kept }
            }
            Some(values) if values.iter().any(|value| cx.index.expr_depends(value)) => Verdict::Unresolvable(format!(
                "the variable ${name} is assigned several times and one assignment is computed from the request"
            )),
            _ => Verdict::Kept,
        };
    }
    if cx.index.expr_depends(arg) { Verdict::Dependent(arg.clone()) } else { Verdict::Kept }
}

/// Whether any call of the callee `owner_key` passes a request-derived value at `position`.
///
/// Every call site of the whole program is inspected (methods are matched by name). A variable
/// argument is read through its assignments in the caller's scope; a spread or named argument
/// is assumed request-dependent. Calls whose callee is not nameable do not count here.
fn callers_pass_request_input(owner_key: &str, position: usize, cx: &Cx<'_, '_>) -> bool {
    let mut found = false;
    let mut scopes: Vec<(Vec<Stmt>, Vec<String>)> = Vec::new();
    let mut top_level: Vec<Stmt> = Vec::new();
    walk_nodes(cx.snapshot, &mut |node| {
        let Node::Stmt(stmt) = node else { return };
        match &stmt.kind {
            StmtKind::FunctionDecl { body, params, .. } => {
                scopes.push((body.clone(), params.iter().map(|param| param.0.clone()).collect()));
            }
            StmtKind::ClassDecl { methods, .. } => {
                for method in methods {
                    scopes.push((method.body.clone(), method.params.iter().map(|param| param.0.clone()).collect()));
                }
            }
            _ => {}
        }
    });
    for stmt in cx.snapshot {
        if !is_declaration(stmt) {
            top_level.push(stmt.clone());
        }
    }
    scopes.push((top_level, Vec::new()));
    for (body, parameters) in &scopes {
        let assignments = scope_assignments(body);
        walk_nodes(body, &mut |node| {
            let Node::Expr(expr) = node else { return };
            let (key, args): (String, &Vec<Expr>) = match &expr.kind {
                ExprKind::FunctionCall { name, args } => {
                    (format!("f:{}", name.as_str().trim_start_matches('\\').to_ascii_lowercase()), args)
                }
                ExprKind::MethodCall { method, args, .. }
                | ExprKind::NullsafeMethodCall { method, args, .. }
                | ExprKind::StaticMethodCall { method, args, .. } => (format!("m:{}", method.to_ascii_lowercase()), args),
                ExprKind::NewObject { class_name, args } => {
                    (format!("c:{}", class_name.as_str().trim_start_matches('\\').to_ascii_lowercase()), args)
                }
                _ => return,
            };
            if key != owner_key {
                return;
            }
            let Some(arg) = args.get(position) else { return };
            let dependent = match &arg.kind {
                ExprKind::Spread(_) | ExprKind::NamedArg { .. } => true,
                ExprKind::Variable(name) if !crate::superglobals::is_superglobal(name) => {
                    !parameters.contains(name)
                        && assignments.get(name).is_some_and(|values| values.iter().any(|v| cx.index.expr_depends_relaxed(v)))
                }
                other => {
                    let _ = other;
                    cx.index.expr_depends_relaxed(arg)
                }
            };
            found |= dependent;
        });
    }
    found
}

/// Rewrites the eligible `new` sites found in one scope's statements.
fn rewrite_scope(
    scope: &mut [Stmt],
    owner: Option<&Owner>,
    assignments: &HashMap<String, Vec<Expr>>,
    cx: &mut Cx<'_, '_>,
) {
    walk_nodes_mut(scope, &mut |node| {
        let NodeMut::Expr(expr) = node else { return };
        let span = expr.span;
        let ExprKind::NewObject { class_name, args } = &mut expr.kind else { return };
        let class_key = class_name.as_str().trim_start_matches('\\').to_ascii_lowercase();
        if !cx.members.contains(&class_key) || args.is_empty() {
            return;
        }
        if args.iter().any(|arg| matches!(arg.kind, ExprKind::Spread(_) | ExprKind::NamedArg { .. })) {
            return;
        }
        let mut kept: Vec<(Expr, Expr)> = Vec::new();
        let mut dependent: Vec<(Expr, Expr)> = Vec::new();
        for (position, arg) in args.iter().enumerate() {
            match classify(arg, owner, assignments, cx) {
                Verdict::Kept => kept.push((e_int(position as i64), arg.clone())),
                Verdict::Dependent(value) => dependent.push((e_int(position as i64), value)),
                Verdict::Unresolvable(reason) => {
                    if cx.failure.is_none() {
                        *cx.failure = Some(CompileError::new(
                            span,
                            &format!(
                                "web handler: argument #{} of `new {}` depends on the request but cannot be rebuilt per request: {reason}. \
                                 Build the handler's request-dependent arguments directly in the constructor call (for example `new {}(..., Request::createFromGlobals())`)",
                                position + 1,
                                class_name.as_str().trim_start_matches('\\'),
                                class_name.as_str().trim_start_matches('\\'),
                            ),
                        ));
                    }
                    return;
                }
            }
        }
        if dependent.is_empty() {
            return;
        }
        let number = cx.sites.len();
        let mut closure_builder = closure();
        let mut captured: Vec<String> = Vec::new();
        for (_, value) in &dependent {
            collect_free_variables(value, &mut captured);
        }
        for name in &captured {
            closure_builder = closure_builder.captures(name);
        }
        let factory = closure_builder.body(vec![s_return(e_array_assoc(dependent))]).build();
        let kept_array = if kept.is_empty() { e_array(vec![]) } else { e_array_assoc(kept) };
        let call = e_call(&format!("\\{}", site_function(number)), vec![kept_array, factory]);
        let class_fq = format!("\\{}", class_name.as_str().trim_start_matches('\\'));
        *args = vec![e_spread(call)];
        cx.sites.push(Site { class_key, class_fq });
    });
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
