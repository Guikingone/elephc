//! Purpose:
//! Two files of `[build] include` that declare one class name with different contents: php loads
//! at most one of them in a run, so each class is compiled under a name of its own and the
//! include of its file gives it the PHP name.
//!
//! Called from:
//! - `crate::build_include::units()` to name and rename the classes of listed files.
//! - `crate::pipeline::compile()` for the copies of those files compiled again by content.
//! - `crate::ir_lower` (activation event) and `crate::types` (the PHP-visible name).
//!
//! Key details:
//! - The compiled name is `<PHP name>@file#<n>`, which no PHP source can write.
//! - Inside its own file every reference to the class follows the rename. Anywhere else the PHP
//!   name is only reachable by a run-time lookup (`new $name`, `class_exists($name)`), which
//!   resolves it through the run-time alias table the activation event fills.

use std::path::{Path, PathBuf};

use crate::errors::CompileError;
use crate::fast_hash::{FastMap, FastSet};
use crate::names::php_symbol_key;
use crate::parser::ast::visit::{walk_nodes, walk_nodes_mut, Node, NodeMut};
use crate::parser::ast::{Program, Stmt, StmtKind};
use crate::span::Span;

/// What separates a PHP name from the number of its file.
pub(crate) const MARK: &str = "@file#";

/// The PHP name of a class compiled under a file variant name, or `None` for any other name.
pub(crate) fn php_name(compiled: &str) -> Option<&str> {
    let (name, number) = compiled.rsplit_once(MARK)?;
    (!number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())).then_some(name)
}

/// The renames of every file that shares a class name with another one: canonical path, then the
/// class's folded PHP name, to the compiled name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileVariants {
    files: FastMap<PathBuf, FastMap<String, String>>,
}

impl FileVariants {
    /// Names the variants of `declared`, the classes of each file in a stable order. A name only
    /// one file declares keeps it.
    pub(crate) fn new(declared: &[(PathBuf, Vec<String>)]) -> Self {
        let mut count: FastMap<String, usize> = FastMap::default();
        for (_, names) in declared {
            for name in names {
                *count.entry(php_symbol_key(name)).or_default() += 1;
            }
        }
        let mut next: FastMap<String, usize> = FastMap::default();
        let mut variants = Self::default();
        for (path, names) in declared {
            for name in names {
                let key = php_symbol_key(name);
                if count[&key] < 2 {
                    continue;
                }
                let number = next.entry(key.clone()).or_default();
                *number += 1;
                variants.files.entry(path.clone()).or_default().insert(key, format!("{name}{MARK}{number}"));
            }
        }
        variants
    }

    /// Whether no class name is shared.
    pub(crate) fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The renamed classes with the file that declares each.
    pub(crate) fn classes(&self) -> impl Iterator<Item = (&Path, &str, &str)> {
        self.files.iter().flat_map(|(path, names)| {
            names.iter().map(|(key, compiled)| (path.as_path(), key.as_str(), compiled.as_str()))
        })
    }

    /// Renames the shared classes in `program`, resolved statements of listed files: their
    /// declarations, their activation events, and the references written in the same file.
    pub(crate) fn rename(&self, program: Program) -> Result<Program, CompileError> {
        if self.is_empty() {
            return Ok(program);
        }
        let mut paths = Paths::default();
        let mut renamed = Vec::with_capacity(program.len());
        for mut stmt in program {
            let aliases = self.in_scope(&stmt, &mut paths);
            if aliases.is_empty() {
                renamed.push(stmt);
                continue;
            }
            walk_nodes_mut(std::slice::from_mut(&mut stmt), &mut |node| {
                let NodeMut::Stmt(stmt) = node else { return };
                let span = stmt.span;
                match &mut stmt.kind {
                    StmtKind::ClassDecl { name, .. } => {
                        if let Some(compiled) = paths.of_span(span).and_then(|path| self.compiled(&path, name)) {
                            *name = compiled;
                        }
                    }
                    StmtKind::ClassLikeActivate { name, source_path, .. } => {
                        if let Some(compiled) = self.compiled(&paths.canonical(source_path), name) {
                            *name = compiled;
                        }
                    }
                    _ => {}
                }
            });
            renamed.extend(crate::name_resolver::rewrite_class_aliases(&[stmt], aliases)?);
        }
        Ok(renamed)
    }

    /// The compiled name `file` gives the class `name`.
    fn compiled(&self, file: &Path, name: &str) -> Option<String> {
        self.files.get(file)?.get(&php_symbol_key(name.trim_start_matches('\\'))).cloned()
    }

    /// The renames that apply to one top-level statement: those of the files it was written in or
    /// activates classes of.
    fn in_scope(&self, stmt: &Stmt, paths: &mut Paths) -> FastMap<String, String> {
        let mut files: FastSet<PathBuf> = FastSet::default();
        walk_nodes(std::slice::from_ref(stmt), &mut |node| {
            files.extend(match node {
                Node::Stmt(stmt) => paths.of_span(stmt.span),
                Node::Expr(expr) => paths.of_span(expr.span),
            });
            if let Node::Stmt(Stmt { kind: StmtKind::ClassLikeActivate { source_path, .. }, .. }) = node {
                files.insert(paths.canonical(source_path));
            }
        });
        files
            .iter()
            .filter_map(|file| self.files.get(file))
            .flat_map(|names| names.iter().map(|(key, compiled)| (key.clone(), compiled.clone())))
            .collect()
    }
}

/// Canonical paths of the source files spans name, each resolved once.
#[derive(Default)]
struct Paths {
    known: FastMap<PathBuf, PathBuf>,
}

impl Paths {
    /// The canonical path of the file `span` was written in.
    fn of_span(&mut self, span: Span) -> Option<PathBuf> {
        Some(self.canonical(Path::new(&span.source_path()?)))
    }

    /// The canonical form of `path`, or the path itself when the file is gone.
    fn canonical(&mut self, path: &Path) -> PathBuf {
        if let Some(known) = self.known.get(path) {
            return known.clone();
        }
        let canonical = crate::source::canonical(path).unwrap_or_else(|_| path.to_path_buf());
        self.known.insert(path.to_path_buf(), canonical.clone());
        canonical
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a shared name gets variants, numbered in file order, and the PHP name reads back.
    #[test]
    fn a_shared_class_name_gets_one_compiled_name_per_file() {
        let variants = FileVariants::new(&[
            (PathBuf::from("/a.php"), vec!["N\\Page".into(), "Alone".into()]),
            (PathBuf::from("/b.php"), vec!["n\\page".into()]),
        ]);
        assert_eq!(variants.compiled(Path::new("/a.php"), "\\N\\Page").as_deref(), Some("N\\Page@file#1"));
        assert_eq!(variants.compiled(Path::new("/b.php"), "N\\Page").as_deref(), Some("n\\page@file#2"));
        assert_eq!(variants.compiled(Path::new("/a.php"), "Alone"), None);
        assert_eq!(php_name("N\\Page@file#12"), Some("N\\Page"));
        assert_eq!(php_name("class@anonymous#3"), None);
        assert_eq!(php_name("Page@file#"), None);
    }
}
