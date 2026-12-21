//! Purpose:
//! Decides, from the parsed program alone, whether an expression's value depends on the HTTP
//! request being served: it reads a request superglobal, request-only input (`php://input`,
//! `getallheaders()`, ...) or reaches code that does, through the call graph.
//!
//! Called from:
//! - `super::handler_worker::intercept_calls()` to split the constructor arguments of the
//!   declared handler into request-independent ones (kept from the bootstrap) and
//!   request-dependent ones (re-evaluated for every request).
//!
//! Key details:
//! - The answer is conservative: when in doubt an expression is request-dependent. A call
//!   through a variable, a dynamic class or an unnamed callee is request-dependent, and so is
//!   any method name that resolves to a body reading the request (methods are matched by name
//!   over every class, since receivers are not typed here).
//! - `$_SERVER['LITERAL']` is request input only for the keys a web server fills per request
//!   (`HTTP_*`, `REQUEST_*`, `QUERY_STRING`, `REMOTE_*`, ...); a boot-time key such as an
//!   environment-style name or the entry script's own path (`SCRIPT_FILENAME`) is not, and neither is `$_ENV`. Any other use of `$_SERVER`
//!   (passing it whole, a computed key) is request-dependent.
//! - No class, function or interface of any framework is named here.

use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};
use crate::parser::ast::visit::{walk_nodes, Node};
use crate::parser::ast::{ClassProperty, Expr, ExprKind, Stmt, StmtKind, StaticReceiver};

/// Superglobals whose content is the current request (or its session).
const REQUEST_SUPERGLOBALS: &[&str] = &["_GET", "_POST", "_COOKIE", "_FILES", "_REQUEST", "_SESSION", "GLOBALS"];

/// Builtins that read the current request or its session state.
const REQUEST_BUILTINS: &[&str] = &[
    "getallheaders",
    "apache_request_headers",
    "filter_input",
    "filter_input_array",
    "filter_has_var",
    "session_start",
    "session_id",
    "http_get_request_body",
];

/// `$_SERVER` key prefixes and names a web server sets for each request.
const REQUEST_SERVER_KEYS: &[&str] = &[
    "HTTP_", "REQUEST_", "REMOTE_", "CONTENT_", "PHP_AUTH_", "REDIRECT_", "QUERY_STRING", "PATH_INFO",
    "ORIG_PATH_INFO", "PATH_TRANSLATED", "SERVER_PROTOCOL", "SERVER_NAME", "SERVER_PORT", "HTTPS",
    "AUTH_TYPE", "DOCUMENT_URI",
];

/// Declarations of a program indexed for the transitive request-dependence walk.
pub(crate) struct DependenceIndex<'a> {
    /// Function bodies by lower-cased name.
    functions: HashMap<String, &'a [Stmt]>,
    /// Method bodies by lower-cased method name, over every class.
    methods: HashMap<String, Vec<&'a [Stmt]>>,
    /// Per lower-cased class: its parent and its own constructor bodies.
    classes: HashMap<String, (Option<String>, Vec<&'a [Stmt]>)>,
    /// Per lower-cased class: its declared properties.
    properties: HashMap<String, Vec<&'a ClassProperty>>,
    /// Lower-cased class key to the class name as declared.
    spelled: HashMap<String, String>,
}

/// Application-scoped storage written from request-dependent values on the rebuild path: it keeps
/// the previous request's value unless it is reset before the arguments are re-evaluated.
#[derive(Default)]
pub(crate) struct StateWrites {
    /// Properties of `$this` (`=`, `??=`, `[]=`, `[] =`).
    pub props: Vec<String>,
    /// Static properties: the receiver as spelled (`None` for `self`/`static`) and the name.
    pub statics: Vec<(Option<String>, String)>,
    /// `static` variables: the key of the function or method holding them, and the variable.
    pub static_vars: Vec<(String, String)>,
}

/// What one scan of a body found: a direct request read, and the callees to follow.
#[derive(Default)]
struct Scan {
    /// Whether the body itself reads the request, or calls something that cannot be named.
    direct: bool,
    /// Keys of the user functions, methods and constructors it calls.
    calls: Vec<String>,
}

impl<'a> DependenceIndex<'a> {
    /// Indexes every function, method and constructor of `program`.
    pub(crate) fn new(program: &'a [Stmt]) -> Self {
        let mut index = DependenceIndex {
            functions: HashMap::default(),
            methods: HashMap::default(),
            classes: HashMap::default(),
            properties: HashMap::default(),
            spelled: HashMap::default(),
        };
        walk_nodes(program, &mut |node| {
            let Node::Stmt(stmt) = node else { return };
            match &stmt.kind {
                StmtKind::FunctionDecl { name, body, .. } => {
                    index.functions.insert(key(name), body.as_slice());
                }
                StmtKind::ClassDecl { name, extends, methods, properties, .. } => {
                    let mut constructors = Vec::new();
                    for method in methods {
                        index.methods.entry(key(&method.name)).or_default().push(method.body.as_slice());
                        if method.name.eq_ignore_ascii_case("__construct") {
                            constructors.push(method.body.as_slice());
                        }
                    }
                    index.spelled.insert(key(name), name.trim_start_matches('\\').to_string());
                    index.properties.insert(key(name), properties.iter().collect());
                    index.classes.insert(key(name), (extends.as_ref().map(|parent| key(parent.as_str())), constructors));
                }
                _ => {}
            }
        });
        index
    }

    /// Whether the value of `expr` may depend on the current request.
    pub(crate) fn expr_depends(&self, expr: &Expr) -> bool {
        self.expr_depends_with(expr, true)
    }

    /// A shallow variant: the expression itself and the bodies of the functions, methods and
    /// constructors it calls directly are searched for request reads, but not what those call in
    /// turn, and a call whose callee cannot be named does not count. Used for the values callers
    /// pass through a parameter, where following the whole call graph (a runtime resolving its
    /// arguments through a context built from `$_SERVER`, say) would taint the application itself.
    pub(crate) fn expr_depends_relaxed(&self, expr: &Expr) -> bool {
        let statement = Stmt::new(StmtKind::ExprStmt(expr.clone()), expr.span);
        let top = scan(std::slice::from_ref(&statement), false);
        if top.direct {
            return true;
        }
        top.calls.iter().any(|call| {
            self.bodies_of(call).into_iter().any(|body| scan(body, false).direct)
        })
    }

    /// Shared body of the two entry points; `strict` makes unnamed callees request-dependent.
    fn expr_depends_with(&self, expr: &Expr, strict: bool) -> bool {
        let statement = Stmt::new(StmtKind::ExprStmt(expr.clone()), expr.span);
        let scan = scan(std::slice::from_ref(&statement), strict);
        if scan.direct {
            return true;
        }
        let mut seen: HashSet<String> = HashSet::default();
        scan.calls.iter().any(|call| self.call_depends(call, &mut seen, strict))
    }

    /// Whether following the callee `call` reaches a request read.
    fn call_depends(&self, call: &str, seen: &mut HashSet<String>, strict: bool) -> bool {
        if !seen.insert(call.to_string()) {
            return false;
        }
        let bodies = self.bodies_of(call);
        bodies.into_iter().any(|body| {
            let scan = scan(body, strict);
            scan.direct || scan.calls.iter().any(|next| self.call_depends(next, seen, strict))
        })
    }

    /// The declaration of `property` on `class` or the nearest ancestor declaring it, with the
    /// lower-cased name of the declaring class.
    pub(crate) fn find_property(&self, class: &str, property: &str) -> Option<(String, &'a ClassProperty)> {
        let mut current = Some(key(class));
        let mut guard = 0;
        while let Some(name) = current {
            guard += 1;
            if guard > 64 {
                break;
            }
            if let Some(found) = self.properties.get(&name).and_then(|all| all.iter().find(|p| p.name == property)) {
                return Some((name, *found));
            }
            current = self.classes.get(&name).and_then(|(parent, _)| parent.clone());
        }
        None
    }

    /// The declared spelling of a lower-cased class key (the key itself when unknown).
    pub(crate) fn spelled(&self, class_key: &str) -> String {
        self.spelled.get(class_key).cloned().unwrap_or_else(|| class_key.to_string())
    }

    /// Every class declaring a static property called `property`, as (lower-cased class, declaration).
    pub(crate) fn static_property_owners(&self, property: &str) -> Vec<(String, &'a ClassProperty)> {
        let mut owners: Vec<(String, &'a ClassProperty)> = self
            .properties
            .iter()
            .flat_map(|(class, all)| {
                all.iter().filter(|p| p.is_static && p.name == property).map(move |p| (class.clone(), *p))
            })
            .collect();
        owners.sort_by(|a, b| a.0.cmp(&b.0));
        owners
    }

    /// Finds the application-scoped slots written from request-dependent values by `exprs` and by
    /// every function, method and constructor they reach (the strict call-graph walk).
    pub(crate) fn state_writes(&self, exprs: &[&Expr]) -> StateWrites {
        let mut out = StateWrites::default();
        let statements: Vec<Stmt> =
            exprs.iter().map(|expr| Stmt::new(StmtKind::ExprStmt((*expr).clone()), expr.span)).collect();
        self.scan_writes(&statements, None, &mut out);
        let mut pending: Vec<String> = scan(&statements, true).calls;
        let mut seen: HashSet<String> = HashSet::default();
        while let Some(call) = pending.pop() {
            if !seen.insert(call.clone()) {
                continue;
            }
            for body in self.bodies_of(&call) {
                self.scan_writes(body, Some(&call), &mut out);
                pending.extend(scan(body, true).calls);
            }
        }
        out.props.sort();
        out.props.dedup();
        out.statics.sort();
        out.statics.dedup();
        out.static_vars.sort();
        out.static_vars.dedup();
        out
    }

    /// Records into `out` the stores of `stmts` whose value is request-dependent and whose target
    /// outlives the call: a property of `$this`, a static property, or a `static` variable.
    fn scan_writes(&self, stmts: &[Stmt], owner: Option<&str>, out: &mut StateWrites) {
        let mut static_names: HashSet<String> = HashSet::default();
        walk_nodes(stmts, &mut |node| {
            if let Node::Stmt(stmt) = node {
                if let StmtKind::StaticVar { name, .. } = &stmt.kind {
                    static_names.insert(name.clone());
                }
            }
        });
        let record_static = |receiver: &StaticReceiver, property: &str, out: &mut StateWrites| match receiver {
            StaticReceiver::Named(name) => {
                out.statics.push((Some(name.as_str().trim_start_matches('\\').to_string()), property.to_string()))
            }
            StaticReceiver::Self_ | StaticReceiver::Static => out.statics.push((None, property.to_string())),
            _ => {}
        };
        walk_nodes(stmts, &mut |node| match node {
            Node::Stmt(stmt) => match &stmt.kind {
                StmtKind::PropertyAssign { object, property, value }
                | StmtKind::PropertyArrayAssign { object, property, value, .. }
                | StmtKind::PropertyArrayPush { object, property, value } => {
                    if matches!(object.kind, ExprKind::This) && self.expr_depends(value) {
                        out.props.push(property.clone());
                    }
                }
                StmtKind::StaticPropertyAssign { receiver, property, value }
                | StmtKind::StaticPropertyArrayPush { receiver, property, value }
                | StmtKind::StaticPropertyArrayAssign { receiver, property, value, .. } => {
                    if self.expr_depends(value) {
                        record_static(receiver, property, out);
                    }
                }
                StmtKind::Assign { name, value }
                | StmtKind::ArrayAssign { array: name, value, .. }
                | StmtKind::ArrayPush { array: name, value } => {
                    if let (Some(owner), true) = (owner, static_names.contains(name)) {
                        if self.expr_depends(value) {
                            out.static_vars.push((owner.to_string(), name.clone()));
                        }
                    }
                }
                _ => {}
            },
            Node::Expr(expr) => {
                let ExprKind::Assignment { target, value, .. } = &expr.kind else { return };
                if !self.expr_depends(value) {
                    return;
                }
                match &target.kind {
                    ExprKind::PropertyAccess { object, property } if matches!(object.kind, ExprKind::This) => {
                        out.props.push(property.clone());
                    }
                    ExprKind::StaticPropertyAccess { receiver, property } => record_static(receiver, property, out),
                    ExprKind::Variable(name) => {
                        if let (Some(owner), true) = (owner, static_names.contains(name)) {
                            out.static_vars.push((owner.to_string(), name.clone()));
                        }
                    }
                    _ => {}
                }
            }
        });
    }

    /// The bodies a callee key (`f:`, `m:` or `c:`) may run.
    fn bodies_of(&self, call: &str) -> Vec<&'a [Stmt]> {
        if let Some(name) = call.strip_prefix("f:") {
            self.functions.get(name).map(|body| vec![*body]).unwrap_or_default()
        } else if let Some(name) = call.strip_prefix("m:") {
            self.methods.get(name).cloned().unwrap_or_default()
        } else if let Some(class) = call.strip_prefix("c:") {
            self.constructor_chain(class)
        } else {
            Vec::new()
        }
    }

    /// The constructor bodies of `class` and of its ancestors.
    fn constructor_chain(&self, class: &str) -> Vec<&'a [Stmt]> {
        let mut bodies = Vec::new();
        let mut current = Some(class.to_string());
        let mut guard = 0;
        while let Some(name) = current {
            guard += 1;
            if guard > 64 {
                break;
            }
            let Some((parent, constructors)) = self.classes.get(&name) else { break };
            bodies.extend(constructors.iter().copied());
            current = parent.clone();
        }
        bodies
    }
}

/// Lower-cased canonical key of a symbol name.
fn key(name: &str) -> String {
    name.trim_start_matches('\\').to_ascii_lowercase()
}

/// Whether `key_name` is a `$_SERVER` entry the web server fills per request.
fn is_request_server_key(key_name: &str) -> bool {
    REQUEST_SERVER_KEYS.iter().any(|prefix| key_name.starts_with(prefix))
}

/// Scans `stmts` once: direct request reads, and the callees to follow. With `strict`, a callee
/// that cannot be named counts as a request read.
fn scan(stmts: &[Stmt], strict: bool) -> Scan {
    let mut result = Scan::default();
    // `$_SERVER` nodes that are the base of a boot-time literal key: harmless.
    let mut benign: HashSet<*const Expr> = HashSet::default();
    walk_nodes(stmts, &mut |node| {
        let Node::Expr(expr) = node else { return };
        match &expr.kind {
            ExprKind::ArrayAccess { array, index } => {
                if let (ExprKind::Variable(name), ExprKind::StringLiteral(literal)) = (&array.kind, &index.kind) {
                    if name == "_SERVER" && !is_request_server_key(literal) {
                        benign.insert(&**array as *const Expr);
                    }
                }
            }
            ExprKind::Variable(name) => {
                if REQUEST_SUPERGLOBALS.contains(&name.as_str()) {
                    result.direct = true;
                } else if name == "_SERVER" && !benign.contains(&(expr as *const Expr)) {
                    result.direct = true;
                }
            }
            ExprKind::StringLiteral(literal) => {
                if literal.to_ascii_lowercase().contains("php://input") {
                    result.direct = true;
                }
            }
            ExprKind::FunctionCall { name, .. } => {
                let function = key(name.as_str());
                if REQUEST_BUILTINS.contains(&function.as_str()) {
                    result.direct = true;
                } else {
                    result.calls.push(format!("f:{function}"));
                }
            }
            ExprKind::MethodCall { method, .. } | ExprKind::NullsafeMethodCall { method, .. } => {
                result.calls.push(format!("m:{}", key(method)));
            }
            ExprKind::StaticMethodCall { method, .. } => {
                result.calls.push(format!("m:{}", key(method)));
            }
            ExprKind::NewObject { class_name, .. } => {
                result.calls.push(format!("c:{}", key(class_name.as_str())));
            }
            // A callee that cannot be named statically may be anything.
            ExprKind::ExprCall { .. }
            | ExprKind::ClosureCall { .. }
            | ExprKind::NewDynamic { .. }
            | ExprKind::NewScopedObject { .. }
            | ExprKind::IncludeValue { .. } => result.direct = strict || result.direct,
            _ => {}
        }
    });
    result
}
