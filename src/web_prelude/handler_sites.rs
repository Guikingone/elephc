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

use super::request_dependence::{DependenceIndex, StateWrites};
use crate::errors::CompileError;
use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};
use crate::parser::ast::visit::{walk_nodes, walk_nodes_mut, Node, NodeMut};
use crate::parser::ast::{BinOp, ClassProperty, Expr, ExprKind, Program, Stmt, StmtKind, TypeExpr, Visibility};
use crate::synthetic_class::{
    class, closure, e_array, e_binop, e_concat, e_concat_all, e_method_call, e_not, e_null_coalesce, e_static_call, e_this, s_prop_assign, s_static, e_array_assoc, e_call, e_closure_call, e_expr_call, e_instance_of, e_int, e_new_fq,
    e_null, e_spread, e_static_prop, e_str, e_var, function, s_array_assign, s_assign, s_expr, s_foreach, s_if,
    s_return, s_static_prop_assign, s_throw, t_array, t_class, t_nullable,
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
    /// The class whose method this is, as spelled (`None` for a function or the top level).
    class_name: Option<String>,
    /// Whether `$this` is bound in the scope (an instance method).
    has_this: bool,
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
    let mut static_vars: Vec<(String, String)> = Vec::new();
    walk_nodes_mut(program, &mut |node| {
        let NodeMut::Stmt(stmt) = node else { return };
        match &mut stmt.kind {
            StmtKind::FunctionDecl { name, body, params, .. } => {
                let owner = Owner {
                    key: format!("f:{}", name.trim_start_matches('\\').to_ascii_lowercase()),
                    params: params.iter().map(|param| param.0.clone()).collect(),
                    class_name: None,
                    has_this: false,
                };
                let mut cx = Cx { members, index: &index, snapshot: &snapshot, sites: &mut sites, failure: &mut failure, static_vars: &mut static_vars };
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
                    let owner = Owner {
                        key,
                        params: method.params.iter().map(|param| param.0.clone()).collect(),
                        class_name: Some(name.trim_start_matches('\\').to_string()),
                        has_this: !method.is_static,
                    };
                    let mut cx = Cx { members, index: &index, snapshot: &snapshot, sites: &mut sites, failure: &mut failure, static_vars: &mut static_vars };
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
        let mut cx = Cx { members, index: &index, snapshot: &snapshot, sites: &mut sites, failure: &mut failure, static_vars: &mut static_vars };
        rewrite_scope(std::slice::from_mut(stmt), None, &assignments, &mut cx);
    }
    guard_static_variables(program, &static_vars);
    match failure {
        Some(error) => Err(error),
        None => Ok(sites),
    }
}

/// Makes every `static` variable in `static_vars` (callee key, variable) request-scoped: right
/// after its declaration a generation check re-initializes it whenever a new request began (the
/// rebuild function bumps `HandlerSites::$generation` per request). Only a declaration at the top
/// level of the body is handled; a nested one is left to the debug-build double evaluation.
fn guard_static_variables(program: &mut Program, static_vars: &[(String, String)]) {
    if static_vars.is_empty() {
        return;
    }
    let tainted = |key: &str, name: &str| static_vars.iter().any(|(k, v)| k == key && v == name);
    walk_nodes_mut(program, &mut |node| {
        let NodeMut::Stmt(stmt) = node else { return };
        match &mut stmt.kind {
            StmtKind::FunctionDecl { name, body, .. } => {
                let key = format!("f:{}", name.trim_start_matches('\\').to_ascii_lowercase());
                guard_body(body, |var| tainted(&key, var));
            }
            StmtKind::ClassDecl { methods, name, .. } => {
                for method in methods.iter_mut() {
                    let key = if method.name.eq_ignore_ascii_case("__construct") {
                        format!("c:{}", name.trim_start_matches('\\').to_ascii_lowercase())
                    } else {
                        format!("m:{}", method.name.to_ascii_lowercase())
                    };
                    guard_body(&mut method.body, |var| tainted(&key, var));
                }
            }
            _ => {}
        }
    });
}

/// Inserts the generation check after each top-level `static` declaration `wanted` accepts.
fn guard_body(body: &mut Vec<Stmt>, wanted: impl Fn(&str) -> bool) {
    let mut index = 0;
    while index < body.len() {
        let StmtKind::StaticVar { name, init } = &body[index].kind else {
            index += 1;
            continue;
        };
        if !wanted(name) {
            index += 1;
            continue;
        }
        let (var, init) = (name.clone(), init.clone());
        let marker = format!("__elephc_web_generation_{var}");
        let generation = || e_static_prop(SITES_CLASS, "generation");
        let guard = vec![
            s_static(&marker, e_int(-1)),
            s_if(
                e_binop(e_var(&marker), BinOp::StrictNotEq, generation()),
                vec![s_assign(&marker, generation()), s_assign(&var, init)],
                vec![],
                None,
            ),
        ];
        let added = guard.len();
        for (offset, stmt) in guard.into_iter().enumerate() {
            body.insert(index + 1 + offset, stmt);
        }
        index += 1 + added;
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
    /// `static` variables written from request input on a rebuild path: (callee key, variable).
    static_vars: &'a mut Vec<(String, String)>,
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
        let values: Vec<&Expr> = dependent.iter().map(|(_, value)| value).collect();
        let writes = cx.index.state_writes(&values);
        let mut body = request_state_resets(&writes, owner, cx.index);
        cx.static_vars.extend(writes.static_vars.iter().cloned());
        body.push(s_return(e_array_assoc(dependent)));
        let factory = closure_builder.body(body).build();
        let kept_array = if kept.is_empty() { e_array(vec![]) } else { e_array_assoc(kept) };
        let call = e_call(&format!("\\{}", site_function(number)), vec![kept_array, factory]);
        let class_fq = format!("\\{}", class_name.as_str().trim_start_matches('\\'));
        *args = vec![e_spread(call)];
        cx.sites.push(Site { class_key, class_fq });
    });
}

/// Local holding `$this` while the factory removes slots.
const SELF_LOCAL: &str = "__elephc_web_self";

/// Statements resetting, before the dependent arguments are re-evaluated, the application-scoped
/// slots `writes` found: each property of `$this` (declared in the site's class chain) and each
/// static property goes back to its declared default (null when it has none and may hold it).
/// A slot that cannot be reset from here (readonly, a private slot of another class, a typed
/// property with no default that cannot be null) is left alone.
fn request_state_resets(writes: &StateWrites, owner: Option<&Owner>, index: &DependenceIndex<'_>) -> Vec<Stmt> {
    let mut resets = Vec::new();
    let Some(owner) = owner else { return resets };
    let Some(site_class) = owner.class_name.as_deref() else { return resets };
    let site_key = site_class.to_ascii_lowercase();
    let default_of = |property: &ClassProperty| -> Option<Expr> {
        match (&property.default, &property.type_expr) {
            (Some(default), _) => Some(default.clone()),
            (None, None) | (None, Some(TypeExpr::Nullable(_))) => Some(e_null()),
            _ => None,
        }
    };
    let allowed = |declaring: &str, property: &ClassProperty| {
        !property.readonly && !(matches!(property.visibility, Visibility::Private) && declaring != site_key)
    };
    if owner.has_this {
        // A closure's `$this` is a boxed `mixed`: removing a slot needs the class, so the removals
        // run against a local the `instanceof` narrows to the site's class.
        let mut removals: Vec<Stmt> = Vec::new();
        for name in &writes.props {
            let Some((declaring, property)) = index.find_property(site_class, name) else { continue };
            if property.is_static || (matches!(property.visibility, Visibility::Private) && declaring != site_key) {
                continue;
            }
            match (&property.default, &property.type_expr, property.readonly) {
                // A typed property with no default starts uninitialized, and a readonly one cannot
                // be assigned twice: `unset` is the only way back to that state.
                (None, Some(_), _) | (_, _, true) => {
                    removals.push(s_expr(e_call(RESET_PROPERTY, vec![e_var(SELF_LOCAL), e_str(name)])));
                }
                (Some(default), _, false) => resets.push(s_prop_assign(e_this(), name, default.clone())),
                (None, None, false) => resets.push(s_prop_assign(e_this(), name, e_null())),
            }
        }
        if !removals.is_empty() {
            resets.push(s_assign(SELF_LOCAL, e_this()));
            resets.push(s_if(e_instance_of(e_var(SELF_LOCAL), &format!("\\{}", site_class.trim_start_matches('\\'))), removals, vec![], None));
        }
    }
    for (receiver, name) in &writes.statics {
        // `self::` and `static::` name the class of the method that wrote the slot, which is not
        // tracked here: every class declaring a static property of that name is reset.
        let candidates: Vec<(String, &ClassProperty)> = match receiver {
            Some(class) => index.find_property(class, name).into_iter().collect(),
            None => index.static_property_owners(name),
        };
        for (declaring, property) in candidates {
            if !property.is_static || !allowed(&declaring, property) {
                continue;
            }
            if let Some(default) = default_of(property) {
                resets.push(s_static_prop_assign(&format!("\\{}", index.spelled(&declaring)), name, default));
            }
        }
    }
    resets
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
    let mut sites_class = class("Elephc\\Web\\HandlerSites")
        .final_()
        .static_prop("generation", crate::synthetic_class::t_int(), Some(e_int(0)))
        .static_prop("seen", t_array(), Some(e_array(vec![])));
    let mut declarations = Vec::new();
    // A new request: `static` variables guarded by `guard_static_variables` re-initialize.
    let mut rebuild_body: Vec<Stmt> = vec![s_static_prop_assign(
        SITES_CLASS,
        "generation",
        e_binop(e_static_prop(SITES_CLASS, "generation"), BinOp::Add, e_int(1)),
    )];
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
                        freshness_checked(
                            &site.class_fq,
                            vec![s_array_assign("args", e_var("position"), e_var("value"))],
                        ),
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
            {
                let mut branch = vec![
                    s_assign("args", e_static_prop(SITES_CLASS, &kept)),
                    s_assign("fresh", e_expr_call(e_static_prop(SITES_CLASS, &factory), vec![])),
                ];
                branch.extend(vec![
                s_foreach(
                    e_var("fresh"),
                    Some("position"),
                    "value",
                    freshness_checked(
                        &site.class_fq,
                        vec![s_array_assign("args", e_var("position"), e_var("value"))],
                    ),
                ),
                s_expr(e_call("\\ksort", vec![e_var("args")])),
                s_assign("built", e_new_fq(&site.class_fq, vec![e_spread(e_var("args"))])),
                s_if(
                    e_instance_of(e_var("built"), handler_class),
                    vec![s_return(e_var("built"))],
                    vec![],
                    None,
                ),
                ]);
                branch
            },
            vec![],
            None,
        ));
    }
    rebuild_body.push(s_return(e_null()));
    let mut all = vec![sites_class.build(), reset_property_function()];
    if cfg!(debug_assertions) {
        all.push(freshness_check_function());
    }
    all.extend(declarations);
    (all, rebuild_body)
}

/// Internal function the rebuild factories call to empty a property a runtime cached from the
/// previous request. Its call is lowered to `unset($object->name)` without php's readonly refusal
/// (`lower_web_reset_property`), so the body here is never the one that runs.
const RESET_PROPERTY: &str = "__elephc_web_reset_property";

/// Declares [`RESET_PROPERTY`] so the checker and name resolution know the call.
fn reset_property_function() -> Stmt {
    function(RESET_PROPERTY)
        .param("object", crate::synthetic_class::t_mixed())
        .param("property", TypeExpr::Str)
        .returns(TypeExpr::Void)
        .body(vec![])
        .build()
}

/// Global function the debug and test builds call for every request-dependent argument.
const FRESHNESS_CHECK: &str = "__elephc_web_site_fresh";

/// Wraps `body` (the statements consuming one dependent argument in `$position`/`$value`) with the
/// freshness check; in a release compiler the body is returned unchanged.
fn freshness_checked(class_fq: &str, mut body: Vec<Stmt>) -> Vec<Stmt> {
    if cfg!(debug_assertions) {
        body.insert(
            0,
            s_expr(e_call(
                &format!("\\{FRESHNESS_CHECK}"),
                vec![e_str(class_fq.trim_start_matches('\\')), e_var("position"), e_var("value")],
            )),
        );
    }
    body
}

/// Builds `__elephc_web_site_fresh(string $class, int $position, mixed $value): void`, the safety
/// net of the compiler's debug and test builds: a request-derived object must be a new one for
/// every request, so a dependent argument that is the very object an earlier request (or the
/// bootstrap) was handed means the value is cached somewhere the per-request reset does not
/// reach. Objects are remembered through `WeakReference`, which neither keeps them alive nor
/// confuses a recycled object id with the earlier object.
fn freshness_check_function() -> Stmt {
    let seen = || e_static_prop(SITES_CLASS, "seen");
    let key = e_concat(e_concat(e_var("class"), e_str("#")), e_var("position"));
    let message = e_concat_all(vec![
        e_str("web handler: argument #"),
        e_binop(e_var("position"), BinOp::Add, e_int(1)),
        e_str(" of `"),
        e_var("class"),
        e_str("` is the very object an earlier request was served: the request-derived value is cached where the per-request reset does not reach"),
    ]);
    function(FRESHNESS_CHECK)
        .param("class", TypeExpr::Str)
        .param("position", crate::synthetic_class::t_int())
        .param("value", crate::synthetic_class::t_mixed())
        .returns(TypeExpr::Void)
        .body(vec![
            s_if(
                e_not(e_call("\\is_object", vec![e_var("value")])),
                vec![crate::synthetic_class::s_return_void()],
                vec![],
                None,
            ),
            s_assign("key", key),
            s_assign("seen", seen()),
            s_assign("previous", e_null_coalesce(crate::synthetic_class::e_index(e_var("seen"), e_var("key")), e_null())),
            s_if(
                e_binop(
                    e_binop(e_var("previous"), BinOp::StrictNotEq, e_null()),
                    BinOp::And,
                    e_binop(e_method_call(e_var("previous"), "get", vec![]), BinOp::StrictEq, e_var("value")),
                ),
                vec![s_throw(e_new_fq("\\LogicException", vec![message]))],
                vec![],
                None,
            ),
            s_array_assign("seen", e_var("key"), e_static_call("\\WeakReference", "create", vec![e_var("value")])),
            s_static_prop_assign(SITES_CLASS, "seen", e_var("seen")),
        ])
        .build()
}
