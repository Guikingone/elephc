//! Purpose:
//! Compiles a literal-path include left inside a larger expression (a call argument, an array
//! element, a ternary arm, ...) whose file no include unit can answer: the file becomes the body
//! of a closure called on the spot, so it runs where php runs it and shares the caller's scope.
//!
//! Called from:
//! - `super::exprs::resolve_expr()` for `ExprKind::IncludeValue`.
//!
//! Key details:
//! - `(function () use (&$a, &$b) { return require X; })()`: the variables the file (and the
//!   literal includes it makes) mentions are captured by reference, so reads and writes reach
//!   the caller; `$this`, `self` and `static` bind as in the caller. The closure's own `return
//!   require X;` is expanded like any other, `_once` rules and declarations included.
//! - Only a build without the interpreter needs it: elsewhere the interpreter runs the file.
//! - Without it the include was a run-time call that found no unit, and the binary answered
//!   "Failed to open stream" for a file that exists.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::fast_hash::FastSet as HashSet;
use crate::parser::ast::visit::{walk_nodes, Node};
use crate::parser::ast::{Expr, ExprKind, Stmt, StmtKind};
use crate::span::Span;

use super::files::resolve_path;
use super::include_path::{fold_include_path, stays_runtime_include};
use super::state::ResolveState;

/// Variables php provides in every scope, and `$this`, which a closure binds by itself.
const AUTOMATIC: &[&str] = &[
    "GLOBALS", "_SERVER", "_GET", "_POST", "_FILES", "_COOKIE", "_SESSION", "_REQUEST", "_ENV",
    "this",
];

/// The closure call that stands for `include path`, or `None` when the include keeps its
/// ordinary compilation: the interpreter is linked, the path is not static, the file does not
/// exist, or an include unit can answer it.
pub(super) fn scoped_include_call(
    path: &Expr,
    once: bool,
    required: bool,
    base_dir: &Path,
    state: &ResolveState,
    span: Span,
) -> Option<Expr> {
    if !crate::no_interpreter::is_enabled() || stays_runtime_include(path, state) {
        return None;
    }
    let file = resolve_path(&fold_include_path(path, state).ok()?, base_dir);
    let file = crate::source::canonical(&file).ok()?;
    if crate::opcache_preload_sources::unit_file_is_eligible(&file, &state.conditional_defines) {
        return None;
    }
    let names = names_of_file(&file, &state.conditional_defines);
    let captures: Vec<String> = names
        .into_iter()
        .filter(|name| !AUTOMATIC.contains(&name.as_str()))
        .collect();
    let include = Expr::new(
        ExprKind::IncludeValue { path: Box::new(path.clone()), once, required },
        span,
    );
    let closure = Expr::new(
        ExprKind::Closure {
            params: Vec::new(),
            param_attributes: Vec::new(),
            variadic: None,
            variadic_by_ref: false,
            variadic_type: None,
            return_type: None,
            body: vec![Stmt::new(StmtKind::Return(Some(include)), span)],
            is_arrow: false,
            is_static: false,
            capture_refs: captures.clone(),
            captures,
            by_ref_return: false,
        },
        span,
    );
    Some(Expr::new(
        ExprKind::ExprCall { callee: Box::new(closure), args: Vec::new() },
        span,
    ))
}

/// Every variable `file` mentions, and every one the literal includes it makes mention.
fn names_of_file(file: &Path, defines: &HashSet<String>) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut seen = HashSet::default();
    let mut pending: Vec<PathBuf> = vec![file.to_path_buf()];
    while let Some(file) = pending.pop() {
        if !seen.insert(file.clone()) {
            continue;
        }
        let Some(program) = crate::opcache_preload_sources::parse_physical_file(&file, defines) else {
            continue;
        };
        crate::scoped_include_units::collect_names(&program, &mut names);
        walk_nodes(&program, &mut |node| {
            let path = match node {
                Node::Expr(expr) => match &expr.kind {
                    ExprKind::IncludeValue { path, .. } => Some(&**path),
                    _ => None,
                },
                Node::Stmt(stmt) => match &stmt.kind {
                    StmtKind::Include { path, .. } => Some(path),
                    _ => None,
                },
            };
            if let Some(path) = path {
                if let Ok(literal) = fold_include_path(path, &ResolveState::default()) {
                    let base = file.parent().unwrap_or(Path::new("."));
                    if let Ok(nested) = crate::source::canonical(&resolve_path(&literal, base)) {
                        pending.push(nested);
                    }
                }
            }
        });
    }
    names
}
