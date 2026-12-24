//! Purpose:
//! Declares every parent, trait and interface of a startup class before the program starts, and
//! leaves a class lazy when one of them cannot be declared.
//!
//! Called from:
//! - `crate::pipeline::compile()`, after the conditional declaration passes: only there is every
//!   activation event of the program in place.
//!
//! Key details:
//! - Only for programs that guard class use: there a declaration loads an undeclared dependency
//!   through the registered loaders, and none is registered yet when a startup declaration runs.
//!   php never asks a loader for a dependency that the same startup step declares.
//! - A startup class is one the autoload pass spliced or the preload script brought, declared by
//!   the program's own flow, under a condition or not. A file the program includes itself keeps
//!   its order, so php's loader calls stay observable there.
//! - Dependencies are declared first of all, wherever their events are: every event of a moved
//!   name is then deactivated, so its cell is raised once. A class is therefore lazy only when
//!   something it names is not in the build at all: a secondary class of a file is found by no
//!   loader, so it must not stay lazy for any other reason.

use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};
use crate::ir_lower::class_activation_guard::declared_dependencies;
use crate::names::php_symbol_key;
use crate::parser::ast::visit::{walk_nodes_mut, NodeMut};
use crate::parser::ast::{Program, Stmt, StmtKind};

/// What the build knows about every class-like name.
#[derive(Default)]
struct Declarations {
    /// One activation event of each name that is declared only when an event runs, wherever the
    /// event is: a function body's too, such as a `require` only a method makes.
    events: HashMap<String, Stmt>,
    /// Names some declaration statement or the compiler itself declares.
    declared: HashSet<String>,
    /// The parent, traits and interfaces each declaration names.
    dependencies: HashMap<String, Vec<String>>,
}

/// The startup classes and what they need declared ahead of them.
#[derive(Default)]
struct Startup {
    /// The startup classes that have dependencies, in the order the flow declares them.
    classes: Vec<String>,
    /// Startup classes some dependency of which can never be declared.
    lazy: HashSet<String>,
    /// Activation events to run first, each after the events of its own dependencies.
    first: Vec<Stmt>,
    /// Names `first` declares.
    moved: HashSet<String>,
}

/// Declares every dependency of a startup class ahead of the program, `autoloaded` naming the
/// classes the autoload pass spliced. A class with a dependency nothing can declare becomes lazy.
pub(crate) fn declare_parents_first(mut program: Program, autoloaded: &HashSet<String>) -> Program {
    let declarations = collect(&mut program);
    let mut classes = Vec::new();
    visit_flow(&mut program, false, &mut |statement, preload| {
        let StmtKind::ClassLikeActivate { name, starts_inactive, .. } = &statement.kind else {
            return;
        };
        let name = key(name);
        if !*starts_inactive && (preload || autoloaded.contains(&name)) {
            classes.push(name.clone());
        }
    });
    let mut startup = Startup::default();
    let mut unknown = HashMap::default();
    for name in classes {
        if !declarations.dependencies.contains_key(&name) || startup.lazy.contains(&name) {
            continue;
        }
        if needs_the_unknown(&name, &declarations, &mut unknown) {
            eprintln!(
                "note: {name} is declared on first use, not at startup: nothing declares everything it names ({})",
                declarations.dependencies[&name].join(", ")
            );
            startup.lazy.insert(name);
        } else {
            declare_dependencies(&name, &declarations, &mut startup);
            startup.classes.push(name);
        }
    }
    if startup.first.is_empty() && startup.lazy.is_empty() {
        return program;
    }
    visit_all(&mut program, &mut |statement| deactivate(statement, &startup.moved));
    visit_flow(&mut program, false, &mut |statement, _| deactivate(statement, &startup.lazy));
    if cfg!(debug_assertions) {
        check(&startup, &declarations);
    }
    let mut out = std::mem::take(&mut startup.first);
    out.append(&mut program);
    out
}

/// Reads the events, declarations and dependencies of the whole program.
fn collect(program: &mut [Stmt]) -> Declarations {
    let mut declarations = Declarations {
        declared: crate::types::builtin_classes::builtin_class_like_names()
            .map(|name| key(name))
            .collect(),
        ..Declarations::default()
    };
    visit_all(program, &mut |statement| match &statement.kind {
        StmtKind::ClassLikeActivate { name, .. } => {
            declarations.events.entry(key(name)).or_insert_with(|| statement.clone());
        }
        _ => {
            if let Some((name, named)) = declared_dependencies(statement) {
                declarations.declared.insert(key(name));
                if !named.is_empty() {
                    let named = named.iter().map(|(name, _)| key(name)).collect();
                    declarations.dependencies.insert(key(name), named);
                }
            }
        }
    });
    declarations
}

/// Calls `visit` on every statement of the program, function and closure bodies included.
fn visit_all(statements: &mut [Stmt], visit: &mut dyn FnMut(&mut Stmt)) {
    walk_nodes_mut(statements, &mut |node| {
        if let NodeMut::Stmt(statement) = node {
            visit(statement);
        }
    });
}

/// Keeps the event from declaring its name, when `names` holds it.
fn deactivate(statement: &mut Stmt, names: &HashSet<String>) {
    if let StmtKind::ClassLikeActivate { name, starts_inactive, .. } = &mut statement.kind {
        if names.contains(&key(name)) {
            *starts_inactive = true;
        }
    }
}

/// Calls `visit` on every statement the file-scope flow can reach, with whether the preload
/// script brought it: `inject_preload_require` gives its `require_once` no source position.
/// Function and closure bodies are not part of the flow.
fn visit_flow(statements: &mut [Stmt], preload: bool, visit: &mut dyn FnMut(&mut Stmt, bool)) {
    for statement in statements {
        let preload = preload
            || (matches!(statement.kind, StmtKind::IncludeOnceGuard { .. })
                && statement.span == crate::span::Span::new(0, 0));
        visit(statement, preload);
        match &mut statement.kind {
            StmtKind::Synthetic(body)
            | StmtKind::NamespaceBlock { body, .. }
            | StmtKind::IncludeOnceGuard { body, .. }
            | StmtKind::While { body, .. }
            | StmtKind::DoWhile { body, .. }
            | StmtKind::For { body, .. }
            | StmtKind::Foreach { body, .. } => visit_flow(body, preload, visit),
            StmtKind::If { then_body, elseif_clauses, else_body, .. } => {
                visit_flow(then_body, preload, visit);
                for (_, body) in elseif_clauses {
                    visit_flow(body, preload, visit);
                }
                if let Some(body) = else_body {
                    visit_flow(body, preload, visit);
                }
            }
            StmtKind::IfDef { then_body, else_body, .. } => {
                visit_flow(then_body, preload, visit);
                if let Some(body) = else_body {
                    visit_flow(body, preload, visit);
                }
            }
            StmtKind::Switch { cases, default, .. } => {
                for (_, body) in cases {
                    visit_flow(body, preload, visit);
                }
                if let Some(body) = default {
                    visit_flow(body, preload, visit);
                }
            }
            StmtKind::Try { try_body, catches, finally_body } => {
                visit_flow(try_body, preload, visit);
                for catch in catches {
                    visit_flow(&mut catch.body, preload, visit);
                }
                if let Some(body) = finally_body {
                    visit_flow(body, preload, visit);
                }
            }
            _ => {}
        }
    }
}

/// Whether some dependency of `name` can never be declared, directly or further up.
fn needs_the_unknown(name: &str, declarations: &Declarations, unknown: &mut HashMap<String, bool>) -> bool {
    if let Some(known) = unknown.get(name) {
        return *known;
    }
    unknown.insert(name.to_string(), false);
    let answer = declarations.dependencies.get(name).into_iter().flatten().any(|dependency| {
        if declarations.events.contains_key(dependency) {
            needs_the_unknown(dependency, declarations, unknown)
        } else {
            !declarations.declared.contains(dependency)
        }
    });
    unknown.insert(name.to_string(), answer);
    answer
}

/// Appends, parent first, an active copy of the event of each dependency of `name`.
fn declare_dependencies(name: &str, declarations: &Declarations, startup: &mut Startup) {
    for dependency in declarations.dependencies.get(name).into_iter().flatten() {
        let Some(event) = declarations.events.get(dependency) else { continue };
        if !startup.moved.insert(dependency.clone()) {
            continue;
        }
        declare_dependencies(dependency, declarations, startup);
        let mut event = event.clone();
        if let StmtKind::ClassLikeActivate { starts_inactive, .. } = &mut event.kind {
            *starts_inactive = false;
        }
        startup.first.push(event);
    }
}

/// Debug builds: every startup class, and every class declared first, must find each dependency
/// that only an event declares already declared first.
fn check(startup: &Startup, declarations: &Declarations) {
    let mut declared = HashSet::default();
    let first = startup.first.iter().filter_map(|statement| match &statement.kind {
        StmtKind::ClassLikeActivate { name, .. } => Some(key(name)),
        _ => None,
    });
    for (name, moved) in first.map(|name| (name, true)).chain(startup.classes.iter().map(|name| (name.clone(), false))) {
        for dependency in declarations.dependencies.get(&name).into_iter().flatten() {
            assert!(
                !declarations.events.contains_key(dependency) || declared.contains(dependency),
                "startup declares {name} before {dependency}, which it names"
            );
        }
        if moved {
            declared.insert(name);
        }
    }
}

/// The case-insensitive lookup key of a class name.
fn key(name: &str) -> String {
    php_symbol_key(name.trim_start_matches('\\'))
}
