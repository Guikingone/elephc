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
use crate::parser::ast::{Expr, ExprKind, Stmt, StmtKind};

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
        };
        walk_nodes(program, &mut |node| {
            let Node::Stmt(stmt) = node else { return };
            match &stmt.kind {
                StmtKind::FunctionDecl { name, body, .. } => {
                    index.functions.insert(key(name), body.as_slice());
                }
                StmtKind::ClassDecl { name, extends, methods, .. } => {
                    let mut constructors = Vec::new();
                    for method in methods {
                        index.methods.entry(key(&method.name)).or_default().push(method.body.as_slice());
                        if method.name.eq_ignore_ascii_case("__construct") {
                            constructors.push(method.body.as_slice());
                        }
                    }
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
