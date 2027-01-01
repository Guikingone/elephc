//! Purpose:
//! Declares the classes of every file an `opcache.preload` script hands to
//! `opcache_compile_file()`, where the script's own flow reaches the call.
//!
//! Called from:
//! - `crate::pipeline::compile()`, after the conditional declaration passes and ahead of
//!   `crate::autoload::parents_first`, which orders the events this pass adds.
//!
//! Key details:
//! - Outside a preload, `opcache_compile_file()` caches a file and declares nothing. Inside one,
//!   php links every compiled class once the script ends and keeps it for each request, whatever
//!   order the files were named in.
//! - The preloaded declarations are in the program already, with events that start inactive
//!   (`opcache_preload_sources::retain_declarations_in`). An active event after the call raises
//!   the cell exactly when the script makes the call, so a script that returns early (Symfony's
//!   under a CLI SAPI) still declares nothing.

use std::path::{Path, PathBuf};

use crate::fast_hash::FastMap as HashMap;
use crate::names::php_symbol_key;
use crate::opcache_preload_sources::fold_literal_path;
use crate::parser::ast::visit::{walk_nodes_mut, NodeMut};
use crate::parser::ast::{ClassLikeKind, ExprKind, Program, Stmt, StmtKind};

/// The activation events of each preloaded file, by canonical path.
type FileEvents = HashMap<PathBuf, Vec<Stmt>>;

/// Adds the events of every class file the preload script compiles; `class_files` maps each
/// class-like the preload supplied to the file declaring it.
pub(crate) fn declare_compiled_files(
    mut program: Program,
    class_files: &HashMap<String, String>,
) -> Program {
    if class_files.is_empty() {
        return program;
    }
    let events = file_events(&mut program, class_files);
    if events.is_empty() {
        return program;
    }
    walk_nodes_mut(&mut program, &mut |node| {
        let NodeMut::Stmt(statement) = node else { return };
        // `inject_preload_require` gives the script's `require_once` no source position. Under
        // `--web` the guard sits in the startup function, so the whole program is searched.
        let is_preload = statement.span == crate::span::Span::new(0, 0);
        if let StmtKind::IncludeOnceGuard { body, .. } = &mut statement.kind {
            if is_preload {
                declare_in(body, &events);
            }
        }
    });
    program
}

/// Collects one active event of each class-like declared by a file in `class_files`.
fn file_events(program: &mut [Stmt], class_files: &HashMap<String, String>) -> FileEvents {
    let mut seen = std::collections::HashSet::new();
    let mut events = FileEvents::default();
    walk_nodes_mut(program, &mut |node| {
        let NodeMut::Stmt(statement) = node else { return };
        let StmtKind::ClassLikeActivate { name, kind, .. } = &statement.kind else { return };
        let key = php_symbol_key(name.trim_start_matches('\\'));
        let Some(file) = class_files.get(&key).filter(|_| *kind != ClassLikeKind::Function) else {
            return;
        };
        if !seen.insert(key) {
            return;
        }
        let mut event = statement.clone();
        if let StmtKind::ClassLikeActivate { starts_inactive, .. } = &mut event.kind {
            *starts_inactive = false;
        }
        events.entry(canonical(Path::new(file))).or_default().push(event);
    });
    events
}

/// Follows each `opcache_compile_file(<literal path>)` statement of `body` with the events of
/// the file it names, in nested blocks too.
fn declare_in(body: &mut [Stmt], events: &FileEvents) {
    for statement in body {
        let span = statement.span;
        match &mut statement.kind {
            StmtKind::ExprStmt(expr) => {
                let ExprKind::FunctionCall { name, args } = &expr.kind else { continue };
                let compiles = args.len() == 1
                    && name
                        .last_segment()
                        .is_some_and(|base| base.eq_ignore_ascii_case("opcache_compile_file"));
                let declared = compiles
                    .then(|| fold_literal_path(&args[0]))
                    .flatten()
                    .and_then(|path| events.get(&canonical(Path::new(&path))));
                if let Some(declared) = declared {
                    let call = std::mem::replace(
                        statement,
                        Stmt::new(StmtKind::Synthetic(Vec::new()), span),
                    );
                    let mut statements = vec![call];
                    statements.extend(declared.iter().cloned());
                    statement.kind = StmtKind::Synthetic(statements);
                }
            }
            StmtKind::Synthetic(body)
            | StmtKind::NamespaceBlock { body, .. }
            | StmtKind::IncludeOnceGuard { body, .. } => declare_in(body, events),
            StmtKind::If { then_body, elseif_clauses, else_body, .. } => {
                declare_in(then_body, events);
                for (_, body) in elseif_clauses {
                    declare_in(body, events);
                }
                if let Some(body) = else_body {
                    declare_in(body, events);
                }
            }
            StmtKind::Try { try_body, catches, finally_body } => {
                declare_in(try_body, events);
                for catch in catches {
                    declare_in(&mut catch.body, events);
                }
                if let Some(body) = finally_body {
                    declare_in(body, events);
                }
            }
            _ => {}
        }
    }
}

/// The canonical form of `path`, or `path` itself when it cannot be resolved.
fn canonical(path: &Path) -> PathBuf {
    crate::source::canonical(path).unwrap_or_else(|_| path.to_path_buf())
}
