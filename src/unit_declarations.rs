//! Purpose:
//! One physical file declares each of its class-likes once, however many ways the build reaches
//! it: inlined by a literal include, loaded by the autoloader or the preload, and compiled again
//! as an include unit (`[build] include`, computed or literal include units).
//!
//! Called from:
//! - `crate::pipeline` before each splice of include-unit functions into the program.
//!
//! Key details:
//! - The key is (class-like name, canonical file of the declaration), so two different files that
//!   declare one name stay two declarations and php's refusal stays.
//! - The unit keeps every statement it runs; only the repeated declaration leaves it.

use std::path::PathBuf;

use crate::fast_hash::{FastMap, FastSet};
use crate::parser::ast::{Program, Stmt, StmtKind};
use crate::span::Span;

/// Drops from `units` the class-likes that `program`, or an earlier unit of `units`, already
/// declares from the same file.
pub(crate) fn drop_held_declarations(program: &[Stmt], units: &mut Program) {
    if units.is_empty() {
        return;
    }
    let mut held = Held::default();
    // At any depth: the resolver leaves the class of a `require` written in a method body
    // (Composer's `loadClassLoader`) where the require was.
    crate::parser::ast::visit::walk_nodes(program, &mut |node| {
        if let crate::parser::ast::visit::Node::Stmt(stmt) = node {
            held.record(stmt);
        }
    });
    held.filter(units);
}

/// The class-likes the program holds, with the canonical path of each source file asked for.
#[derive(Default)]
struct Held {
    declarations: FastSet<(String, PathBuf)>,
    paths: FastMap<String, PathBuf>,
}

impl Held {
    /// The (name, file) key of a class-like declaration, `None` for any other statement or one
    /// the compiler wrote itself.
    fn key(&mut self, name: &str, span: Span) -> Option<(String, PathBuf)> {
        let source = span.source_path()?;
        let path = self
            .paths
            .entry(source)
            .or_insert_with_key(|source| {
                std::fs::canonicalize(source).unwrap_or_else(|_| PathBuf::from(source))
            })
            .clone();
        Some((crate::names::php_symbol_key(name.trim_start_matches('\\')), path))
    }

    /// Records `stmt` when it declares a class-like.
    fn record(&mut self, stmt: &Stmt) {
        if let StmtKind::ClassDecl { name, .. }
        | StmtKind::InterfaceDecl { name, .. }
        | StmtKind::TraitDecl { name, .. }
        | StmtKind::EnumDecl { name, .. } = &stmt.kind
        {
            if let Some(key) = self.key(name, stmt.span) {
                self.declarations.insert(key);
            }
        }
    }

    /// Removes repeated class-likes from `body` and its blocks, recording the ones it keeps.
    fn filter(&mut self, body: &mut Vec<Stmt>) {
        body.retain_mut(|stmt| {
            let span = stmt.span;
            match &mut stmt.kind {
                StmtKind::ClassDecl { name, .. }
                | StmtKind::InterfaceDecl { name, .. }
                | StmtKind::TraitDecl { name, .. }
                | StmtKind::EnumDecl { name, .. } => match self.key(name, span) {
                    Some(key) => self.declarations.insert(key),
                    None => true,
                },
                StmtKind::If { then_body, elseif_clauses, else_body, .. } => {
                    self.filter(then_body);
                    for (_, body) in elseif_clauses {
                        self.filter(body);
                    }
                    if let Some(body) = else_body {
                        self.filter(body);
                    }
                    true
                }
                StmtKind::Synthetic(body)
                | StmtKind::IncludeOnceGuard { body, .. }
                | StmtKind::NamespaceBlock { body, .. }
                | StmtKind::FunctionDecl { body, .. } => {
                    self.filter(body);
                    true
                }
                _ => true,
            }
        });
    }
}
