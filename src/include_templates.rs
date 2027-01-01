//! Purpose:
//! Builds the "template" variant of a compiled include unit, which answers the include of a file
//! written after the build that differs from the compiled source only in scalar literals used as
//! values: a cache entry the program dumps again with another build time, in another directory.
//!
//! Called from:
//! - `crate::pipeline::compile()`, beside the include twin.
//!
//! Key details:
//! - Only a file that reads `__DIR__` or `__FILE__` and declares nothing gets a variant: the unit
//!   and the variant take the values and the location of the file actually included, and the
//!   exact-bytes answer (`crate::include_twins`) cannot serve such a file.
//! - A hole is a literal in a value position of a file-level statement (an array value, an
//!   assigned or returned value, a `new` argument, a ternary arm). Keys, names, conditions,
//!   include paths, function arguments and anything under a closure stay fixed bytes.
//! - A data file the program writes with its own objects and calls is answered by the same
//!   dispatch function, from the reader's description (`crate::include_data_rules`).
//! - The variant is an AST rewrite of the parsed file; no PHP text is produced.

use std::path::Path;

use elephc_datafile::{encode_table, read_scalar, Scalar, Template};

use crate::fast_hash::FastSet as HashSet;
use crate::parser::ast::visit::{walk_nodes, walk_nodes_mut, Node, NodeMut};
use crate::parser::ast::{ArrayEntry, BinOp, Expr, ExprKind, Program, Stmt, StmtKind, TypeExpr};
use crate::synthetic_class::{
    e_array_assoc, e_bool,
    e_assign, e_binop, e_call, e_concat_all, e_index, e_int, e_neg, e_new_fq, e_str, e_var, function,
    internal_declarations, s_expr, s_if, s_return, s_throw, t_mixed,
};

/// What stands for `__DIR__` and `__FILE__` until they become variables; no file spells a NUL.
const DIR_MARK: &str = "\u{0}__elephc_dir";
const FILE_MARK: &str = "\u{0}__elephc_file";

/// The variant of one unit: the function and the bytes its file is matched against.
pub(crate) struct Variant {
    /// The number of holes, which the function takes after the directory and the file.
    pub holes: usize,
    pub template: Template,
    pub declaration: Stmt,
}

/// Name of the generated function dispatching a matched file to its variant.
pub(crate) const INCLUDE_TEMPLATE_FUNCTION: &str = "__elephc_include_template";

/// The variants of a program: their functions, the dispatch function, and the table the run-time
/// reader matches a file against. Empty when no unit has a variant.
#[derive(Default)]
pub(crate) struct Variants {
    pub declarations: Program,
    pub table: Vec<u8>,
}

/// Builds the variant of every unit whose file admits one, and the code answering the data files
/// the program writes as `written` says.
pub(crate) fn variants(
    units: &[crate::ir::IncludeUnit],
    defines: &HashSet<String>,
    written: &crate::include_data_rules::Written,
) -> Variants {
    let mut ordered: Vec<&crate::ir::IncludeUnit> = units.iter().collect();
    ordered.sort_by(|left, right| left.canonical_path.cmp(&right.canonical_path));
    let mut built: Vec<Variant> = Vec::new();
    for unit in ordered {
        let Some(next) = variant(built.len() as u32, &unit.canonical_path, defines) else { continue };
        // Two files with the same fixed bytes are one variant: the values come from the file.
        if !built.iter().any(|kept| kept.template.chunks == next.template.chunks) {
            built.push(next);
        }
    }
    let makes_values = !written.rules.is_empty();
    if built.is_empty() && !makes_values {
        return Variants::default();
    }
    let mut table = encode_table(&built.iter().map(|variant| variant.template.clone()).collect::<Vec<_>>());
    let mut dispatch = internal_declarations(|| vec![dispatch_function(&built, makes_values)]);
    if makes_values {
        written.rules.encode(&mut table);
        dispatch.extend(internal_declarations(|| crate::include_data_rules::declarations(written)));
    }
    if built.is_empty() {
        return Variants { declarations: dispatch, table };
    }
    let base_dir = units[0].canonical_path.parent().unwrap_or(Path::new("/")).to_path_buf();
    let functions = built.into_iter().map(|variant| variant.declaration).collect();
    let Ok((resolved, _, _)) =
        crate::resolver::resolve_collecting_includes_continuing(functions, &base_dir, defines)
    else {
        return Variants::default();
    };
    let Ok(mut declarations) = crate::name_resolver::resolve(resolved) else {
        return Variants::default();
    };
    declarations.extend(dispatch);
    Variants { declarations, table }
}

/// ```php
/// function __elephc_include_template(string $path, mixed $match): mixed {
///     $real = realpath($path);
///     $values = $match[1];
///     if ($match[0] === -1) { return __elephc_include_data_value($match[1]); }
///     if ($match[0] === <id>) { return <variant>(dirname($real), $real, $values[0], ...); }
///     throw new \Error("Cannot include '" . $path . "': ...");
/// }
/// ```
fn dispatch_function(built: &[Variant], makes_values: bool) -> Stmt {
    let mut body = vec![
        s_expr(e_assign(e_var("real"), e_call("realpath", vec![e_var("path")]))),
        // Unserialized here, so that the values are an ordinary local: a throw releases them.
        s_expr(e_assign(
            e_var("found"),
            e_call(
                "unserialize",
                vec![e_var("match"), e_array_assoc(vec![(e_str("allowed_classes"), e_bool(false))])],
            ),
        )),
        s_expr(e_assign(e_var("values"), e_index(e_var("found"), e_int(1)))),
    ];
    if makes_values {
        body.push(s_if(
            e_binop(
                e_index(e_var("found"), e_int(0)),
                BinOp::StrictEq,
                e_neg(e_int(-elephc_datafile::DEFERRED_ID)),
            ),
            vec![s_return(e_call(
                crate::include_data_rules::DATA_VALUE_FUNCTION,
                vec![e_var("values")],
            ))],
            Vec::new(),
            None,
        ));
    }
    body.extend(built.iter().map(|variant| {
        let id = variant.template.id;
        let mut args = vec![e_call("dirname", vec![e_var("real")]), e_var("real")];
        args.extend((0..variant.holes).map(|index| e_index(e_var("values"), e_int(index as i64))));
        s_if(
            e_binop(e_index(e_var("found"), e_int(0)), BinOp::StrictEq, e_int(id.into())),
            vec![s_return(e_call(&variant_name(id), args))],
            Vec::new(),
            None,
        )
    }));
    body.push(s_throw(e_new_fq(
        "Error",
        vec![e_concat_all(vec![
            e_str("Cannot include '"),
            e_var("path"),
            e_str("': its content is not one this build compiled; rebuild the application"),
        ])],
    )));
    function(INCLUDE_TEMPLATE_FUNCTION)
        .param("path", TypeExpr::Str)
        .param("match", TypeExpr::Str)
        .returns(t_mixed())
        .body(body)
        .build()
}

/// Name of the variant numbered `id`.
pub(crate) fn variant_name(id: u32) -> String {
    format!("__elephc_include_template_unit_{id}")
}

/// Name of the variable receiving hole `index`.
fn hole_name(index: usize) -> String {
    format!("__elephc_hole_{index}")
}

/// Builds the variant numbered `id` of the file at `path`, or `None` when its shape admits none.
pub(crate) fn variant(id: u32, path: &Path, defines: &HashSet<String>) -> Option<Variant> {
    let source = String::from_utf8(crate::source::read_physical_bytes(path).ok()?.to_vec()).ok()?;
    if !reads_its_location(source.as_bytes()) {
        return None;
    }
    let mode = crate::source::SourceMode::from_path(path);
    let tokens = crate::lexer::tokenize_with_mode(&source, mode).ok()?;
    let parsed = crate::parser::parse_with_mode(&tokens, mode).ok()?;
    let marked = crate::magic_constants::substitute_literal_file_constants(
        parsed,
        FILE_MARK.to_string(),
        DIR_MARK.to_string(),
    );
    let mut body =
        crate::source::finalize_physical_program(marked, &source, path, mode, defines).ok()?;
    if !declares_nothing(&body) {
        return None;
    }
    let lines = line_starts(&source);
    let mut holes = Vec::new();
    let mut punch = Punch { source: &source, lines: &lines, holes: &mut holes };
    for stmt in &mut body {
        punch.statement(stmt);
    }
    holes.sort_unstable();
    locate(&mut body);
    body.push(Stmt::new(
        StmtKind::Return(Some(Expr::new(ExprKind::IntLiteral(1), crate::span::Span::dummy()))),
        crate::span::Span::dummy(),
    ));
    let mut declaration = function(&variant_name(id))
        .param("__elephc_dir", t_mixed())
        .param("__elephc_file", t_mixed())
        .returns(t_mixed());
    for index in 0..holes.len() {
        declaration = declaration.param(&hole_name(index), t_mixed());
    }
    Some(Variant {
        holes: holes.len(),
        template: Template::cut(id, source.as_bytes(), &holes),
        declaration: declaration.body(body).build(),
    })
}

/// Whether the source spells `__DIR__` or `__FILE__`, in any case.
fn reads_its_location(content: &[u8]) -> bool {
    let upper = content.to_ascii_uppercase();
    [b"__DIR__".as_slice(), b"__FILE__".as_slice()]
        .iter()
        .any(|magic| upper.windows(magic.len()).any(|window| window == *magic))
}

/// Whether the file declares nothing and holds no code whose variables are not its own: a
/// declaration or a closure could not receive the values, and another magic constant would name
/// the variant function.
fn declares_nothing(body: &[Stmt]) -> bool {
    let mut plain = true;
    walk_nodes(body, &mut |node| match node {
        Node::Stmt(stmt) => {
            plain &= !matches!(
                stmt.kind,
                StmtKind::FunctionDecl { .. }
                    | StmtKind::ClassDecl { .. }
                    | StmtKind::InterfaceDecl { .. }
                    | StmtKind::TraitDecl { .. }
                    | StmtKind::EnumDecl { .. }
                    | StmtKind::NamespaceDecl { .. }
                    | StmtKind::NamespaceBlock { .. }
                    | StmtKind::ConstDecl { .. }
                    | StmtKind::StaticVar { .. }
                    | StmtKind::Global { .. }
            );
        }
        Node::Expr(expr) => {
            plain &= !matches!(expr.kind, ExprKind::Closure { .. } | ExprKind::MagicConstant(_));
        }
    });
    plain
}

/// The byte offset at which each line starts, lines counted from one.
fn line_starts(source: &str) -> Vec<usize> {
    std::iter::once(0).chain(source.match_indices('\n').map(|(at, _)| at + 1)).collect()
}

/// Turns the literals in value positions into variables, recording where each one stood.
struct Punch<'a> {
    source: &'a str,
    lines: &'a [usize],
    holes: &'a mut Vec<(usize, usize)>,
}

impl Punch<'_> {
    /// Visits the value positions of one file-level statement. Conditions are not visited.
    fn statement(&mut self, stmt: &mut Stmt) {
        match &mut stmt.kind {
            StmtKind::Assign { value, .. }
            | StmtKind::ArrayPush { value, .. }
            | StmtKind::Return(Some(value)) => self.value(value),
            StmtKind::ExprStmt(expr) => {
                if let ExprKind::Assignment { value, .. } = &mut expr.kind {
                    self.value(value);
                }
            }
            StmtKind::If { then_body, elseif_clauses, else_body, .. } => {
                then_body.iter_mut().for_each(|stmt| self.statement(stmt));
                for (_, body) in elseif_clauses {
                    body.iter_mut().for_each(|stmt| self.statement(stmt));
                }
                if let Some(body) = else_body {
                    body.iter_mut().for_each(|stmt| self.statement(stmt));
                }
            }
            StmtKind::Synthetic(body) => body.iter_mut().for_each(|stmt| self.statement(stmt)),
            _ => {}
        }
    }

    /// Visits an expression whose result is a value the file builds.
    fn value(&mut self, expr: &mut Expr) {
        match &mut expr.kind {
            ExprKind::ArrayLiteral(items) => items.iter_mut().for_each(|item| self.value(item)),
            ExprKind::ArrayLiteralAssoc(pairs) => {
                pairs.iter_mut().for_each(|(_, value)| self.value(value))
            }
            ExprKind::ArrayLiteralMixed(entries) => {
                for entry in entries {
                    if let ArrayEntry::Keyed(_, value) | ArrayEntry::Value(value) = entry {
                        self.value(value);
                    }
                }
            }
            ExprKind::NewObject { args, .. } => args.iter_mut().for_each(|arg| self.value(arg)),
            ExprKind::NamedArg { value, .. } => self.value(value),
            // The sign stays a fixed byte: the hole is the number.
            ExprKind::Negate(inner) => self.literal(inner),
            ExprKind::Ternary { then_expr, else_expr, .. } => {
                self.value(then_expr);
                self.value(else_expr);
            }
            ExprKind::NullCoalesce { value, default } => {
                self.value(value);
                self.value(default);
            }
            ExprKind::Assignment { value, .. } => self.value(value),
            _ => self.literal(expr),
        }
    }

    /// Makes `expr` a hole when it is a literal the run-time reader reads back to the same value
    /// from the bytes at its position.
    fn literal(&mut self, expr: &mut Expr) {
        let Some(start) = self.offset(expr.span.line, expr.span.col) else { return };
        let bytes = self.source.as_bytes();
        let begins = bytes
            .get(start)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'\'' | b'"' | b'.'));
        if !begins {
            return;
        }
        let Some((read, end)) = read_scalar(bytes, start) else { return };
        let same = match (&expr.kind, &read) {
            (ExprKind::StringLiteral(text), Scalar::Str(bytes)) => text.as_bytes() == bytes,
            (ExprKind::IntLiteral(a), Scalar::Int(b)) => a == b,
            (ExprKind::FloatLiteral(a), Scalar::Float(b)) => a.to_bits() == b.to_bits(),
            (ExprKind::BoolLiteral(a), Scalar::Bool(b)) => a == b,
            (ExprKind::Null, Scalar::Null) => true,
            _ => false,
        };
        if !same {
            return;
        }
        expr.kind = ExprKind::Variable(hole_name(self.holes.len()));
        self.holes.push((start, end));
    }

    /// The byte offset of the one-based `line` and character `column`.
    fn offset(&self, line: u32, column: u32) -> Option<usize> {
        let start = *self.lines.get((line as usize).checked_sub(1)?)?;
        let rest = self.source.get(start..)?;
        rest.char_indices()
            .nth((column as usize).checked_sub(1)?)
            .map(|(at, _)| start + at)
    }
}

/// Replaces the marks with the variables holding the included file's location, and gives a bare
/// `return;` its value, which a `mixed` function must spell.
fn locate(body: &mut [Stmt]) {
    walk_nodes_mut(body, &mut |node| match node {
        NodeMut::Expr(expr) => {
            if let ExprKind::StringLiteral(text) = &expr.kind {
                let name = match text.as_str() {
                    DIR_MARK => "__elephc_dir",
                    FILE_MARK => "__elephc_file",
                    _ => return,
                };
                expr.kind = ExprKind::Variable(name.to_string());
            }
        }
        NodeMut::Stmt(stmt) => {
            if matches!(stmt.kind, StmtKind::Return(None)) {
                stmt.kind = StmtKind::Return(Some(Expr::new(ExprKind::Null, stmt.span)));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    //! Unit tests of where the holes fall.

    use super::*;

    /// The variant of `source`, written to a file of its own.
    fn variant_of(name: &str, source: &str) -> Option<Variant> {
        let dir = std::env::temp_dir().join(format!("elephc_template_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("entry.php");
        std::fs::write(&path, source).unwrap();
        let built = variant(0, &path, &HashSet::default());
        std::fs::remove_dir_all(&dir).unwrap();
        built
    }

    /// The bytes standing in the holes of `source`.
    fn holes(source: &str, variant: &Variant) -> Vec<String> {
        let mut rest = source.as_bytes();
        let chunks = &variant.template.chunks;
        let mut found = Vec::new();
        for (at, chunk) in chunks.iter().enumerate() {
            rest = &rest[chunk.len()..];
            if let Some(next) = chunks.get(at + 1) {
                let end = rest.windows(next.len()).position(|window| window == next).unwrap();
                found.push(String::from_utf8_lossy(&rest[..end]).into_owned());
                rest = &rest[end..];
            }
        }
        found
    }

    /// Array values, `new` arguments and ternary arms are holes; keys, names, conditions,
    /// include paths, call arguments and the location are not.
    #[test]
    fn only_values_are_holes() {
        let source = "<?php\n\
            if (\\class_exists('A', false)) {\n} elseif (!include __DIR__.'/a.php') {\n    touch(__DIR__.'/b');\n    return;\n}\n\
            return new \\A(['k' => 'é1', 'n' => -5, 'h' => <<<X\nx\nX\n, 'm' => in_array(PHP_SAPI, ['cli'], true) ? 'web=0' : null], __DIR__.'/c');\n";
        let built = variant_of("values", source).expect("a variant");
        assert_eq!(holes(source, &built), ["'é1'", "5", "'web=0'", "null"]);
        assert_eq!(built.holes, 4);
    }

    /// A file that declares something, holds a closure, or does not read its location has none.
    #[test]
    fn other_shapes_have_no_variant() {
        for (name, source) in [
            ("function", "<?php\nfunction f() {}\nreturn __DIR__;\n"),
            ("closure", "<?php\nreturn [__DIR__, fn () => 1];\n"),
            ("plain", "<?php\nreturn ['a' => 1];\n"),
        ] {
            assert!(variant_of(name, source).is_none(), "{name}");
        }
    }
}
