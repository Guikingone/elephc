//! Purpose:
//! Makes the location of a declaring file under `[build] include` a value of the run: a program
//! that writes its cache into another directory runs the same compiled classes there, and their
//! `__DIR__` / `__FILE__` name the file that was included.
//!
//! Called from:
//! - `crate::pipeline::compile()`, which sets the files before anything is parsed.
//! - `crate::source::finalize_physical_program()`, which rewrites the magic constants.
//! - `crate::include_twins`, which binds the location before running a unit for another path.
//!
//! Key details:
//! - A file qualifies when it declares a class-like and spells `__DIR__` / `__FILE__` only inside
//!   method or function bodies and their parameter defaults; php fixes any other position when it
//!   compiles the file, so such a file keeps its constants and answers its own path only.
//! - The location is a PHP static local, one per unit and per request: a web reset clears it.
//! - It is bound once, only while the class is not declared yet; unbound means the compiled path.

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use crate::fast_hash::FastMap;
use crate::parser::ast::visit::{walk_expr_nodes, walk_nodes, Node};
use crate::parser::ast::{Expr, ExprKind, MagicConstant, Program, Stmt, StmtKind};
use crate::synthetic_class::{
    e_array_assoc, e_assign, e_binop, e_call, e_index, e_null_coalesce, e_str, e_var, function,
    s_expr, s_if, s_return, s_static,
};

/// Name of the generated function holding the bound locations.
pub(crate) const UNIT_FILE_FUNCTION: &str = "__elephc_unit_file";

/// The relocatable files of this compilation: canonical path to the first class-like it declares.
static FILES: RwLock<Option<FastMap<PathBuf, String>>> = RwLock::new(None);

/// Selects the relocatable files among the `[build] include` files, replacing any earlier choice.
pub(crate) fn set_files(files: &[crate::build_include::ListedFile]) {
    let chosen: FastMap<PathBuf, String> = files
        .iter()
        .filter_map(|file| Some((file.path.clone(), declared_name(&file.path)?)))
        .collect();
    *FILES.write().unwrap_or_else(|poison| poison.into_inner()) = Some(chosen);
}

/// The class-like that stands for the relocatable file at `path`, or `None` for any other file.
pub(crate) fn class_of(path: &Path) -> Option<String> {
    let files = FILES.read().unwrap_or_else(|poison| poison.into_inner());
    files.as_ref()?.get(path).cloned()
}

/// Whether any file of this compilation is relocatable.
pub(crate) fn is_used() -> bool {
    let files = FILES.read().unwrap_or_else(|poison| poison.into_inner());
    files.as_ref().is_some_and(|files| !files.is_empty())
}

/// Rewrites `__DIR__` / `__FILE__` of a relocatable file into reads of its bound location.
pub(crate) fn apply(program: Program, path: &Path) -> Program {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if class_of(&canonical).is_none() {
        return program;
    }
    let compiled = canonical.display().to_string();
    // Built anew for each occurrence: a synthesized call needs a span of its own.
    let file = move || {
        e_call(&format!("\\{UNIT_FILE_FUNCTION}"), vec![e_str(&compiled), e_str("")])
    };
    crate::magic_constants::replace_file_constants(program, &|constant| match constant {
        MagicConstant::Dir => e_call("\\dirname", vec![file()]),
        _ => file(),
    })
}

/// The first class-like of the file at `path` when its location constants are all relocatable.
fn declared_name(path: &Path) -> Option<String> {
    let source = String::from_utf8(crate::source::read_physical_bytes(path).ok()?.to_vec()).ok()?;
    let mode = crate::source::SourceMode::from_path(path);
    let tokens = crate::lexer::tokenize_with_mode(&source, mode).ok()?;
    let spelled = tokens
        .iter()
        .filter(|(token, _)| matches!(token, crate::lexer::Token::DunderDir | crate::lexer::Token::DunderFile))
        .count();
    if spelled == 0 {
        return None;
    }
    // The parser's own tree: every later stage has already folded the constants.
    let program = crate::parser::parse_with_mode(&tokens, mode).ok()?;
    if count_in_bodies(&program) != spelled {
        return None;
    }
    crate::build_include::declared_class_likes(&program).into_iter().next()
}

/// Counts the location constants inside the bodies and parameter defaults of the declarations
/// that can become a read at run time. A `static` initialiser cannot: it is left uncounted, as
/// are the positions the walk never enters (properties, class constants, attributes).
fn count_in_bodies(stmts: &[Stmt]) -> usize {
    let (mut found, mut fixed) = (0, 0);
    let mut count = |node: Node<'_>| match node {
        Node::Expr(expr) => found += usize::from(is_location(expr)),
        Node::Stmt(stmt) => {
            if let StmtKind::StaticVar { init, .. } = &stmt.kind {
                walk_expr_nodes(init, &mut |node| {
                    if let Node::Expr(expr) = node {
                        fixed += usize::from(is_location(expr));
                    }
                });
            }
        }
    };
    visit_declarations(stmts, &mut count);
    found - fixed
}

/// Whether the expression is `__DIR__` or `__FILE__`.
fn is_location(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::MagicConstant(MagicConstant::Dir | MagicConstant::File))
}

/// Calls `visit` for every node of every method and function body and parameter default.
fn visit_declarations(stmts: &[Stmt], visit: &mut dyn FnMut(Node<'_>)) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::ClassDecl { methods, .. }
            | StmtKind::EnumDecl { methods, .. }
            | StmtKind::TraitDecl { methods, .. } => {
                for method in methods {
                    for (_, _, default, _) in &method.params {
                        if let Some(default) = default {
                            walk_expr_nodes(default, visit);
                        }
                    }
                    walk_nodes(&method.body, visit);
                }
            }
            StmtKind::FunctionDecl { params, body, .. } => {
                for (_, _, default, _) in params {
                    if let Some(default) = default {
                        walk_expr_nodes(default, visit);
                    }
                }
                walk_nodes(body, visit);
            }
            StmtKind::NamespaceBlock { body, .. } | StmtKind::Synthetic(body) => {
                visit_declarations(body, visit);
            }
            StmtKind::If { then_body, elseif_clauses, else_body, .. } => {
                visit_declarations(then_body, visit);
                for (_, body) in elseif_clauses {
                    visit_declarations(body, visit);
                }
                if let Some(body) = else_body {
                    visit_declarations(body, visit);
                }
            }
            _ => {}
        }
    }
}

/// ```php
/// function __elephc_unit_file(string $compiled, string $actual): string {
///     static $files = ['' => ''];
///     if ($actual !== '') { $files[$compiled] = $actual; return $actual; }
///     return $files[$compiled] ?? $compiled;
/// }
/// ```
pub(crate) fn unit_file_function() -> Stmt {
    function(UNIT_FILE_FUNCTION)
        .param("compiled", crate::parser::ast::TypeExpr::Str)
        .param("actual", crate::parser::ast::TypeExpr::Str)
        .returns(crate::parser::ast::TypeExpr::Str)
        .body(vec![
            // Seeded: an empty literal has no key type.
            s_static("files", e_array_assoc(vec![(e_str(""), e_str(""))])),
            s_if(
                e_binop(e_var("actual"), crate::parser::ast::BinOp::StrictNotEq, e_str("")),
                vec![
                    s_expr(e_assign(e_index(e_var("files"), e_var("compiled")), e_var("actual"))),
                    s_return(e_var("actual")),
                ],
                Vec::new(),
                None,
            ),
            s_return(e_null_coalesce(e_index(e_var("files"), e_var("compiled")), e_var("compiled"))),
        ])
        .build()
}
