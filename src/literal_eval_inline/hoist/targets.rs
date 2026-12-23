//! Purpose:
//! Records the callees one physical file shows to exist, so the hoisting moves an `eval` out of a
//! call's arguments only when php would have reached the arguments.
//!
//! Called from:
//! - `crate::literal_eval_inline::apply()` builds it; `super::Take` queries it.
//!
//! Key details:
//! - Only builtins and declarations at the top level of this file count: a conditional or
//!   another file's declaration may not exist when the call runs.
//! - A user class counts only without a parent, interfaces or traits, so php hoists it.
//! - Names are matched before name resolution: a file with several namespaces only trusts
//!   builtins, and an imported alias is never trusted.

use std::collections::{HashMap, HashSet};

use crate::names::Name;
use crate::parser::ast::{Program, StaticReceiver, Stmt, StmtKind, Visibility};

/// A class the file declares unconditionally.
#[derive(Default)]
struct Class {
    /// Whether `new` can construct it from anywhere.
    constructible: bool,
    /// Lowercased names of its public static methods.
    statics: HashSet<String>,
}

/// The callees a file shows to exist.
#[derive(Default)]
pub(in crate::literal_eval_inline) struct Targets {
    /// How many namespace declarations the file holds.
    namespaces: usize,
    /// Lowercased names of the functions declared at top level.
    functions: HashSet<String>,
    /// Classes declared at top level, by lowercased name.
    classes: HashMap<String, Class>,
    /// Lowercased aliases the file's `use` statements introduce.
    imported: HashSet<String>,
}

impl Targets {
    /// Reads the top-level declarations of `program`.
    pub(in crate::literal_eval_inline) fn of(program: &Program) -> Self {
        let mut targets = Targets::default();
        targets.read(program);
        targets
    }

    /// Records the declarations of one statement list.
    fn read(&mut self, list: &[Stmt]) {
        for stmt in list {
            match &stmt.kind {
                StmtKind::NamespaceDecl { .. } => self.namespaces += 1,
                StmtKind::NamespaceBlock { body, .. } => {
                    self.namespaces += 1;
                    self.read(body);
                }
                StmtKind::Synthetic(body) => self.read(body),
                StmtKind::UseDecl { imports } => {
                    for import in imports {
                        self.imported.insert(import.alias.to_ascii_lowercase());
                    }
                }
                StmtKind::FunctionDecl { name, .. } => {
                    self.functions.insert(name.to_ascii_lowercase());
                }
                StmtKind::ClassDecl { name, extends, implements, trait_uses, is_abstract, methods, .. }
                    if extends.is_none() && implements.is_empty() && trait_uses.is_empty() =>
                {
                    let constructor_public = methods
                        .iter()
                        .filter(|method| method.name.eq_ignore_ascii_case("__construct"))
                        .all(|method| method.visibility == Visibility::Public);
                    let statics = methods
                        .iter()
                        .filter(|method| {
                            method.is_static && !method.is_abstract && method.visibility == Visibility::Public
                        })
                        .map(|method| method.name.to_ascii_lowercase())
                        .collect();
                    let class = Class { constructible: !*is_abstract && constructor_public, statics };
                    self.classes.insert(name.to_ascii_lowercase(), class);
                }
                _ => {}
            }
        }
    }

    /// The lowercased global or current-namespace name a written name stands for, and whether
    /// this file's own declarations may answer it.
    fn written(&self, name: &Name) -> Option<(String, bool)> {
        let key = name.as_str().trim_start_matches('\\').to_ascii_lowercase();
        if key.contains('\\') || self.imported.contains(&key) {
            return None;
        }
        let limit = if name.is_fully_qualified() { 0 } else { 1 };
        Some((key, self.namespaces <= limit))
    }

    /// Whether calling `name` reaches its arguments.
    pub(super) fn function(&self, name: &Name) -> bool {
        self.written(name).is_some_and(|(key, local)| {
            crate::name_resolver::is_builtin_function(&key)
                || crate::name_resolver::canonical_compat_prelude_function_name(&key).is_some()
                || (local && self.functions.contains(&key))
        })
    }

    /// Whether `new name(...)` reaches its arguments.
    pub(super) fn class(&self, name: &Name) -> bool {
        self.written(name).is_some_and(|(key, local)| {
            let global = self.namespaces == 0 || name.is_fully_qualified();
            (global
                && crate::types::builtin_classes::builtin_class_like_names()
                    .any(|builtin| builtin.eq_ignore_ascii_case(&key)))
                || (local && self.classes.get(&key).is_some_and(|class| class.constructible))
        })
    }

    /// Whether `receiver::method(...)` reaches its arguments.
    pub(super) fn static_method(&self, receiver: &StaticReceiver, method: &str) -> bool {
        let StaticReceiver::Named(name) = receiver else { return false };
        self.written(name).is_some_and(|(key, local)| {
            let method = method.to_ascii_lowercase();
            local && self.classes.get(&key).is_some_and(|class| class.statics.contains(&method))
        })
    }
}
