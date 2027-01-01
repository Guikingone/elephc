//! Purpose:
//! `[build] include` of `elephc.toml`: the PHP files the project asks to have compiled although
//! no include names them statically (generated caches). Each becomes an include unit, so a
//! run-time include of its path activates compiled code; nothing of it runs or is declared before.
//!
//! Called from:
//! - `crate::project_build::apply_to_build()` to expand the entries into files.
//! - `crate::pipeline::compile()` to build the units.
//!
//! Key details:
//! - An entry is a file, a directory or a glob (`*`, `?`, `**`), relative to the manifest, and may
//!   not leave the project directory. A directory or glob contributes its PHP files only.
//! - Byte-identical files that do not read their own location share one unit function; any other
//!   file has a unit of its own path, even when a relative path repeats across directories.
//! - Two listed files with different contents may declare one class name: each class is compiled
//!   under a name of its own (`crate::class_file_variants`). An interface, trait or enum shared
//!   that way, and any shared name in a build with the interpreter, is a build error naming both
//!   files and the entry.
//! - A file that reads variables of its includer cannot run as a unit and is left out.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::class_file_variants::FileVariants;
use crate::errors::CompileError;
use crate::fast_hash::{FastMap, FastSet};
use crate::ir::IncludeUnit;
use crate::parser::ast::visit::{walk_nodes, Node};
use crate::parser::ast::{Expr, ExprKind, Program, Stmt, StmtKind};
use crate::span::Span;

/// One file a manifest entry named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListedFile {
    /// Canonical path of the file.
    pub(crate) path: PathBuf,
    /// The `include` entry that named it first, as written.
    pub(crate) entry: String,
}

/// The directories holding the listed files, each once.
pub(crate) fn directories(listed: &[ListedFile]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> =
        listed.iter().filter_map(|file| file.path.parent().map(Path::to_path_buf)).collect();
    found.sort();
    found.dedup();
    found
}

/// Expands the manifest's `include` entries into the canonical PHP files they name, in path order
/// and without duplicates. The error names the offending entry.
pub(crate) fn resolve_entries(entries: &[String], manifest_dir: &Path) -> Result<Vec<ListedFile>, String> {
    let root = manifest_dir
        .canonicalize()
        .map_err(|error| format!("cannot resolve {}: {error}", manifest_dir.display()))?;
    let mut files: Vec<ListedFile> = Vec::new();
    let mut seen = FastSet::default();
    for entry in entries {
        let fail = |why: &str| format!("[build] include: `{entry}` {why}");
        if entry.is_empty() || Path::new(entry).is_absolute() {
            return Err(fail("must be a path relative to elephc.toml"));
        }
        let mut found = Vec::new();
        if entry.contains(['*', '?']) {
            let parts: Vec<&str> = entry.split('/').filter(|part| *part != "." && !part.is_empty()).collect();
            let mut matched = Vec::new();
            expand_glob(&root, &parts, &mut matched);
            for path in matched {
                collect_php(&path, &mut found);
            }
        } else {
            let path = root.join(entry);
            if !path.exists() {
                return Err(fail("does not exist"));
            }
            if path.is_file() && !is_php(&path) {
                return Err(fail("is not a PHP file"));
            }
            collect_php(&path, &mut found);
        }
        if found.is_empty() {
            return Err(fail("matches no PHP file"));
        }
        found.sort();
        for path in found {
            let path = crate::source::canonical(&path).map_err(|error| fail(&format!("cannot be read: {error}")))?;
            if !path.starts_with(&root) {
                return Err(fail("leaves the project directory"));
            }
            if seen.insert(path.clone()) {
                files.push(ListedFile { path, entry: entry.clone() });
            }
        }
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(files)
}

/// Appends `path` when it is a PHP file, or the PHP files below it when it is a directory.
fn collect_php(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        crate::opcache_preload_sources::collect_php_files(path, out);
    } else if is_php(path) {
        out.push(path.to_path_buf());
    }
}

/// Whether an include of `path` would run PHP: a `.php` name or a leading open tag.
fn is_php(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "php")
        || std::fs::read(path).is_ok_and(|bytes| bytes.starts_with(b"<?php"))
}

/// Appends every path below `base` that the glob segments match; `**` spans any depth.
fn expand_glob(base: &Path, parts: &[&str], out: &mut Vec<PathBuf>) {
    let Some((part, rest)) = parts.split_first() else {
        out.push(base.to_path_buf());
        return;
    };
    if *part == "**" {
        expand_glob(base, rest, out);
        for child in children(base).into_iter().filter(|child| child.is_dir()) {
            expand_glob(&child, parts, out);
        }
    } else if part.contains(['*', '?']) {
        for child in children(base) {
            let name = child.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            if segment_matches(part.as_bytes(), name.as_bytes()) {
                expand_glob(&child, rest, out);
            }
        }
    } else {
        let child = base.join(part);
        if child.exists() {
            expand_glob(&child, rest, out);
        }
    }
}

/// The entries of a directory, or none for anything else.
fn children(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default()
}

/// Matches one path segment against `*` and `?`; a leading dot must be spelled out.
fn segment_matches(pattern: &[u8], name: &[u8]) -> bool {
    if name.first() == Some(&b'.') && pattern.first() != Some(&b'.') {
        return false;
    }
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if p < pattern.len() && pattern[p] == b'*' {
            star = Some((p, n));
            p += 1;
        } else if p < pattern.len() && (pattern[p] == b'?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if let Some((star_p, star_n)) = star {
            p = star_p + 1;
            n = star_n + 1;
            star = Some((star_p, star_n + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|byte| *byte == b'*')
}

/// What [`units`] adds to the compilation.
#[derive(Default)]
pub(crate) struct ListedUnits {
    /// The unit functions, resolved and name-resolved.
    pub(crate) functions: Program,
    /// One record per listed path.
    pub(crate) units: Vec<IncludeUnit>,
    /// Class-like key to declaring file, for reflection and deferral.
    pub(crate) class_files: FastMap<String, String>,
    /// The classes several listed files declare, renamed in `functions` already.
    pub(crate) variants: FileVariants,
}

/// Builds one include unit per listed file that `known` does not already cover. `known_classes` maps
/// the folded class-likes of the units in `known` to the file that declares each: a listed file
/// with the same contents shares that file's unit, and a class both declare with different contents
/// gets two names.
pub(crate) fn units(
    files: &[ListedFile],
    defines: &FastSet<String>,
    known: &[IncludeUnit],
    known_classes: &FastMap<String, String>,
) -> Result<ListedUnits, CompileError> {
    let mut listed = ListedUnits::default();
    let mut functions = Vec::new();
    let mut by_content: FastMap<[u8; 32], String> = FastMap::default();
    let mut declared: FastMap<String, (PathBuf, String, bool)> = FastMap::default();
    let mut declared_by_file: Vec<(PathBuf, Vec<String>)> = Vec::new();
    let known_functions: FastMap<&Path, &str> =
        known.iter().map(|unit| (unit.canonical_path.as_path(), unit.function.as_str())).collect();
    let mut compared: FastSet<PathBuf> = FastSet::default();
    for file in files {
        let path = &file.path;
        if known.iter().chain(&listed.units).any(|unit| unit.canonical_path == *path) {
            continue;
        }
        let program = crate::opcache_preload_sources::parse_physical_file(path, defines);
        if program.as_deref().is_some_and(reads_includer_scope) {
            continue;
        }
        let names = program.as_deref().map(declared_class_likes).unwrap_or_default();
        // The units that declare one of these names already, compared once each.
        for name in &names {
            let Some(held) = known_classes.get(&crate::names::php_symbol_key(name)) else { continue };
            let held = crate::source::canonical(Path::new(held)).unwrap_or_else(|_| PathBuf::from(held));
            if held == *path || !compared.insert(held.clone()) {
                continue;
            }
            // A preloaded class file is not always a unit: it becomes one here, for the files that
            // share its bytes.
            let function = match known_functions.get(held.as_path()) {
                Some(function) => function.to_string(),
                None => {
                    let function = crate::opcache_preload_sources::unit_function_name(&held);
                    functions.push(crate::opcache_preload_sources::unit_function_decl(&function, &held, Span::dummy()));
                    listed.units.push(IncludeUnit { canonical_path: held.clone(), function: function.clone() });
                    function
                }
            };
            let (digest, located) = content_identity(&held)?;
            if !located {
                by_content.entry(digest).or_insert(function);
            }
            let program = crate::opcache_preload_sources::parse_physical_file(&held, defines).unwrap_or_default();
            let classes = declared_classes(&program);
            for name in declared_class_likes(&program) {
                let is_class = classes.contains(&name) && crate::no_interpreter::is_enabled();
                declared.insert(
                    crate::names::php_symbol_key(&name),
                    (held.clone(), "opcache.preload".to_string(), is_class),
                );
            }
            declared_by_file.push((held, classes));
        }
        let (digest, located) = content_identity(path)?;
        if let Some(function) = (!located).then(|| by_content.get(&digest).cloned()).flatten() {
            listed.units.push(IncludeUnit { canonical_path: path.clone(), function });
            continue;
        }
        let classes = program.as_deref().map(declared_classes).unwrap_or_default();
        for name in &names {
            let is_class = classes.contains(name) && crate::no_interpreter::is_enabled();
            let Some((first, first_entry, first_is_class)) = declared
                .insert(crate::names::php_symbol_key(name), (path.clone(), file.entry.to_string(), is_class))
            else {
                continue;
            };
            if !(is_class && first_is_class) {
                return Err(CompileError::new(
                    Span::dummy(),
                    &format!(
                        "[build] include: {name} is declared with different contents by {} (entry `{}`) and {} \
                         (entry `{}`); only classes may share a name, in a build without the interpreter",
                        first.display(),
                        first_entry,
                        path.display(),
                        file.entry,
                    ),
                ));
            }
        }
        declared_by_file.push((path.clone(), classes));
        let function = crate::opcache_preload_sources::unit_function_name(path);
        functions.push(crate::opcache_preload_sources::unit_function_decl(&function, path, Span::dummy()));
        if !located {
            by_content.insert(digest, function.clone());
        }
        listed.units.push(IncludeUnit { canonical_path: path.clone(), function });
    }
    if functions.is_empty() {
        return Ok(listed);
    }
    let base_dir = listed.units[0].canonical_path.parent().unwrap_or(Path::new("/")).to_path_buf();
    // php loads one of two listed files that declare a function, never both: they are variants.
    let alternatives = listed.units.iter().map(|unit| unit.canonical_path.clone()).collect();
    let (resolved, _, sources) = crate::resolver::with_exclusive_files(alternatives, || {
        crate::resolver::resolve_collecting_includes_continuing(functions, &base_dir, defines)
    })?;
    for (name, path) in sources.class_likes {
        listed
            .class_files
            .entry(crate::names::php_symbol_key(name.trim_start_matches('\\')))
            .or_insert(path);
    }
    listed.variants = FileVariants::new(&declared_by_file);
    for (path, shared, compiled) in listed.variants.classes() {
        listed.class_files.remove(shared);
        listed.class_files.insert(crate::names::php_symbol_key(compiled), path.display().to_string());
    }
    listed.functions = listed.variants.rename(crate::name_resolver::resolve(resolved)?)?;
    Ok(listed)
}

/// The digest of a file's bytes, and whether the file reads its own location.
fn content_identity(path: &Path) -> Result<([u8; 32], bool), CompileError> {
    let content = crate::source::read_physical_bytes(path)
        .map_err(|error| CompileError::new(Span::dummy(), &format!("cannot read {}: {error}", path.display())))?;
    let located = [&b"__DIR__"[..], b"__FILE__"]
        .iter()
        .any(|needle| content.windows(needle.len()).any(|window| window.eq_ignore_ascii_case(needle)));
    Ok((Sha256::digest(&content).into(), located))
}

/// The fully qualified names of the class-likes a file declares, each once.
pub(crate) fn declared_class_likes(program: &[Stmt]) -> Vec<String> {
    let mut names = Vec::new();
    collect_class_likes(program, "", &mut names);
    names.sort();
    names.dedup();
    names
}

/// The names of [`declared_class_likes`] that a `class` statement declares.
fn declared_classes(program: &[Stmt]) -> Vec<String> {
    let mut others = program.to_vec();
    crate::parser::ast::visit::walk_nodes_mut(&mut others, &mut |node| {
        if let crate::parser::ast::visit::NodeMut::Stmt(stmt) = node {
            if matches!(stmt.kind, StmtKind::ClassDecl { .. }) {
                stmt.kind = StmtKind::Synthetic(Vec::new());
            }
        }
    });
    let others = declared_class_likes(&others);
    declared_class_likes(program).into_iter().filter(|name| !others.contains(name)).collect()
}

/// Appends the class-likes of `stmts` under `namespace`, following the file's namespace statements
/// and the blocks a declaration may be guarded by.
fn collect_class_likes(stmts: &[Stmt], namespace: &str, out: &mut Vec<String>) {
    let mut current = namespace.to_string();
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::NamespaceDecl { name } => {
                current = name.as_ref().map(|name| name.as_str().to_string()).unwrap_or_default();
            }
            StmtKind::NamespaceBlock { name, body } => {
                let name = name.as_ref().map(|name| name.as_str().to_string()).unwrap_or_default();
                collect_class_likes(body, &name, out);
            }
            StmtKind::ClassDecl { name, .. } if name.contains("class@anonymous") => {}
            StmtKind::ClassDecl { name, .. }
            | StmtKind::InterfaceDecl { name, .. }
            | StmtKind::TraitDecl { name, .. }
            | StmtKind::EnumDecl { name, .. }
            | StmtKind::PackedClassDecl { name, .. } => {
                let name = name.trim_start_matches('\\');
                out.push(if current.is_empty() || name.contains('\\') {
                    name.to_string()
                } else {
                    format!("{current}\\{name}")
                });
            }
            StmtKind::Synthetic(body) => collect_class_likes(body, &current, out),
            StmtKind::If { then_body, elseif_clauses, else_body, .. } => {
                collect_class_likes(then_body, &current, out);
                for (_, body) in elseif_clauses {
                    collect_class_likes(body, &current, out);
                }
                if let Some(body) = else_body {
                    collect_class_likes(body, &current, out);
                }
            }
            _ => {}
        }
    }
}

/// Whether the file's top level reads something only its includer has: a variable it never
/// assigns, `$this`, or a function that reads the scope by name.
fn reads_includer_scope(program: &[Stmt]) -> bool {
    let mut assigned: FastSet<String> = [
        "GLOBALS", "_SERVER", "_GET", "_POST", "_FILES", "_COOKIE", "_SESSION", "_REQUEST", "_ENV",
    ]
    .iter()
    .map(|name| name.to_string())
    .collect();
    let mut read = FastSet::default();
    let mut by_name = false;
    for stmt in program {
        if matches!(
            stmt.kind,
            StmtKind::FunctionDecl { .. }
                | StmtKind::ClassDecl { .. }
                | StmtKind::InterfaceDecl { .. }
                | StmtKind::TraitDecl { .. }
                | StmtKind::EnumDecl { .. }
        ) {
            continue;
        }
        walk_nodes(std::slice::from_ref(stmt), &mut |node| match node {
            Node::Stmt(stmt) => match &stmt.kind {
                StmtKind::Assign { name, .. } | StmtKind::TypedAssign { name, .. } | StmtKind::StaticVar { name, .. } => {
                    assigned.insert(name.clone());
                }
                StmtKind::ArrayPush { array, .. } | StmtKind::ArrayAssign { array, .. } => {
                    assigned.insert(array.clone());
                }
                StmtKind::ListUnpack { vars, .. } | StmtKind::Global { vars } => assigned.extend(vars.iter().cloned()),
                StmtKind::Foreach { key_var, value_var, .. } => {
                    assigned.insert(value_var.clone());
                    assigned.extend(key_var.clone());
                }
                StmtKind::Try { catches, .. } => assigned.extend(catches.iter().filter_map(|c| c.variable.clone())),
                _ => {}
            },
            Node::Expr(Expr { kind, .. }) => match kind {
                ExprKind::Assignment { target, .. } => {
                    if let ExprKind::Variable(name) = &target.kind {
                        assigned.insert(name.clone());
                    }
                }
                ExprKind::Closure { params, variadic, captures, is_arrow, .. } => {
                    assigned.extend(params.iter().map(|param| param.0.clone()));
                    assigned.extend(variadic.clone());
                    if !is_arrow {
                        read.extend(captures.iter().cloned());
                    }
                }
                ExprKind::Variable(name) => {
                    read.insert(name.clone());
                }
                ExprKind::This => by_name = true,
                ExprKind::FunctionCall { name, .. }
                    if ["get_defined_vars", "compact", "extract", "func_get_args"]
                        .iter()
                        .any(|scoped| name.as_str().trim_start_matches('\\').eq_ignore_ascii_case(scoped)) =>
                {
                    by_name = true;
                }
                _ => {}
            },
        });
    }
    by_name || read.iter().any(|name| !assigned.contains(name))
}

#[cfg(test)]
mod tests {
    use super::segment_matches;

    /// `*` and `?` match within one segment, and a leading dot must be written.
    #[test]
    fn a_glob_segment_matches_like_a_shell() {
        assert!(segment_matches(b"*.php", b"routes.php"));
        assert!(segment_matches(b"App_*Container?.php", b"App_KernelContainer1.php"));
        assert!(!segment_matches(b"*.php", b"routes.php.meta"));
        assert!(!segment_matches(b"*", b".hidden"));
        assert!(segment_matches(b".*", b".hidden"));
    }
}
