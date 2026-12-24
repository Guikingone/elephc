//! Purpose:
//! Orders the classes the autoload pass declares at startup so that a parent, trait or interface
//! is declared before the class that names it.
//!
//! Called from:
//! - `crate::autoload::run_collecting_included_on_compiler_stack`, once all files are spliced.
//!
//! Key details:
//! - Only for programs that guard class use: there a declaration loads an undeclared dependency
//!   through the registered loaders, and none is registered yet when a startup declaration runs.
//!   php never asks a loader for a dependency that the same startup step declares.
//! - A dependency moved ahead keeps its declaration where it was; only its activation moves, so
//!   the original event no longer raises the cell a second time.

use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};
use crate::ir_lower::class_activation_guard::declared_dependencies;
use crate::names::php_symbol_key;
use crate::parser::ast::{Program, Stmt, StmtKind};

/// Moves the activation of every autoloaded dependency of a startup-declared class ahead of it.
pub(super) fn declare_parents_first(program: Program, autoloaded: &HashSet<String>) -> Program {
    let mut events: HashMap<String, Stmt> = HashMap::default();
    let mut dependencies: HashMap<String, Vec<String>> = HashMap::default();
    crate::parser::ast::visit::walk_stmts(&program, &mut |statement| {
        if let StmtKind::ClassLikeActivate { name, .. } = &statement.kind {
            let key = key(name);
            if autoloaded.contains(&key) {
                events.entry(key).or_insert_with(|| statement.clone());
            }
        } else if let Some((name, named)) = declared_dependencies(statement) {
            dependencies.insert(key(name), named.iter().map(|(name, _)| key(name)).collect());
        }
    });
    let mut declared: HashSet<String> = HashSet::default();
    let mut moved: HashSet<String> = HashSet::default();
    let mut ahead: HashMap<usize, Vec<Stmt>> = HashMap::default();
    for (index, statement) in program.iter().enumerate() {
        let StmtKind::ClassLikeActivate { name, starts_inactive: false, .. } = &statement.kind else {
            continue;
        };
        let name = key(name);
        if !events.contains_key(&name) || moved.contains(&name) {
            continue;
        }
        let mut before = Vec::new();
        declare_dependencies(&name, &events, &dependencies, &mut declared, &mut moved, &mut before);
        declared.insert(name);
        if !before.is_empty() {
            ahead.insert(index, before);
        }
    }
    if ahead.is_empty() {
        return program;
    }
    let mut out = Program::with_capacity(program.len() + moved.len());
    for (index, mut statement) in program.into_iter().enumerate() {
        if let StmtKind::ClassLikeActivate { name, starts_inactive, .. } = &mut statement.kind {
            if moved.contains(&key(name)) {
                *starts_inactive = true;
            }
        }
        if let Some(before) = ahead.remove(&index) {
            out.extend(before);
        }
        out.push(statement);
    }
    out
}

/// Appends, parent first, an active copy of the event of each dependency of `name` that nothing
/// ahead of this point declares.
fn declare_dependencies(
    name: &str,
    events: &HashMap<String, Stmt>,
    dependencies: &HashMap<String, Vec<String>>,
    declared: &mut HashSet<String>,
    moved: &mut HashSet<String>,
    out: &mut Vec<Stmt>,
) {
    for dependency in dependencies.get(name).into_iter().flatten() {
        let Some(event) = events.get(dependency) else { continue };
        if !declared.insert(dependency.clone()) {
            continue;
        }
        declare_dependencies(dependency, events, dependencies, declared, moved, out);
        let mut event = event.clone();
        if let StmtKind::ClassLikeActivate { starts_inactive, .. } = &mut event.kind {
            *starts_inactive = false;
        }
        moved.insert(dependency.clone());
        out.push(event);
    }
}

/// The case-insensitive lookup key of a class name.
fn key(name: &str) -> String {
    php_symbol_key(name.trim_start_matches('\\'))
}
