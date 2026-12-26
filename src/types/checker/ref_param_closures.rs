//! Purpose:
//! Finds every closure and arrow function of the program together with the storage scope key the
//! checker and EIR lowering give its body, so the by-reference widening pre-pass can treat a
//! closure's parameters like a function's.
//!
//! Called from:
//! - `Checker::scan_widened_ref_params` (`ref_param_widening`).
//!
//! Key details:
//! - The key is `nested_loop_storage_scope(enclosing body, closure span)`, a function of the
//!   source position alone, so this walk needs no particular order. A trait method flattened into
//!   several classes yields one key per class, as its bodies do.

use crate::parser::ast::visit::{walk_nodes, Node};
use crate::parser::ast::{Expr, ExprKind, Program, Stmt, StmtKind, TypeExpr};
use crate::types::traits::FlattenedClass;
use crate::types::{nested_loop_storage_scope, TOP_LEVEL_SCOPE};

use super::Checker;

/// One closure body that declares at least one by-reference parameter.
pub(super) struct ClosureBody<'a> {
    pub(super) scope: String,
    pub(super) class: Option<String>,
    pub(super) params: Vec<(String, Option<TypeExpr>, bool)>,
    pub(super) body: &'a [Stmt],
}

impl Checker {
    /// Returns every closure of the program that takes a parameter by reference, at any depth.
    pub(super) fn by_ref_closure_bodies<'a>(
        &self,
        program: &'a Program,
        classes: &'a [FlattenedClass],
    ) -> Vec<ClosureBody<'a>> {
        let mut out = Vec::new();
        collect(program, TOP_LEVEL_SCOPE, None, &mut out);
        for (name, body) in declared_functions(program) {
            let key = self
                .canonical_function_name_folded(name)
                .unwrap_or_else(|| name.to_string());
            collect(body, &key, None, &mut out);
        }
        for class in classes {
            for method in class.methods.iter().filter(|method| method.has_body) {
                let scope = format!("{}::{}", class.name, method.name);
                collect(&method.body, &scope, Some(&class.name), &mut out);
            }
        }
        out
    }
}

/// Every function declaration of the program at any depth: top-level, inside a block
/// (`if (!function_exists(...))`), inside another function or a method.
pub(super) fn declared_functions(program: &Program) -> Vec<(&str, &[Stmt])> {
    let mut found: Vec<(&str, &[Stmt])> = Vec::new();
    walk_nodes(program, &mut |node| {
        if let Node::Stmt(Stmt { kind: StmtKind::FunctionDecl { name, body, .. }, .. }) = node {
            found.push((name, body));
        }
    });
    found
}

/// Records the by-reference closures written in `stmts`, the body known as `parent`, and recurses
/// into each closure's own body under its nested key.
fn collect<'a>(
    stmts: &'a [Stmt],
    parent: &str,
    class: Option<&str>,
    out: &mut Vec<ClosureBody<'a>>,
) {
    for expr in direct_closures(stmts) {
        let ExprKind::Closure { params, body, .. } = &expr.kind else {
            continue;
        };
        let scope = nested_loop_storage_scope(parent, expr.span);
        if params.iter().any(|(_, _, _, by_ref)| *by_ref) {
            out.push(ClosureBody {
                scope: scope.clone(),
                class: class.map(str::to_string),
                params: params
                    .iter()
                    .map(|(name, type_expr, _, by_ref)| (name.clone(), type_expr.clone(), *by_ref))
                    .collect(),
                body,
            });
        }
        collect(body, &scope, class, out);
    }
}

/// The closures of `stmts` that are not inside another closure or a nested declaration.
fn direct_closures(stmts: &[Stmt]) -> Vec<&Expr> {
    let mut found = Vec::new();
    // Pre-order: the nodes of a skipped body follow its owner, so they are counted off.
    let mut skip = 0usize;
    walk_nodes(stmts, &mut |node| {
        if skip > 0 {
            skip -= 1;
            return;
        }
        match node {
            Node::Stmt(stmt) => match &stmt.kind {
                StmtKind::FunctionDecl { body, .. } => skip = count_nodes(body),
                StmtKind::ClassDecl { methods, .. }
                | StmtKind::EnumDecl { methods, .. }
                | StmtKind::InterfaceDecl { methods, .. }
                | StmtKind::TraitDecl { methods, .. } => {
                    skip = methods.iter().map(|method| count_nodes(&method.body)).sum();
                }
                _ => {}
            },
            Node::Expr(expr) => {
                if let ExprKind::Closure { body, .. } = &expr.kind {
                    skip = count_nodes(body);
                    found.push(expr);
                }
            }
        }
    });
    found
}

/// The number of nodes `walk_nodes` reports for `stmts`.
fn count_nodes(stmts: &[Stmt]) -> usize {
    let mut count = 0;
    walk_nodes(stmts, &mut |_| count += 1);
    count
}
