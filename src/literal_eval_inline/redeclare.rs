//! Purpose:
//! Turns the checker's refusal of a name an inlined literal `eval` declares again into php's
//! "Cannot redeclare" fatal, raised where the fragment's declaration stood.
//!
//! Called from:
//! - `super::contain_in_program()`.
//!
//! Key details:
//! - The fatal is uncatchable, as php's compile fatals are.
//! - The declaration to replace is the fragment's, found by name: the diagnostic may point at
//!   either of the two, or carry no position at all (builtin classes).
//! - "previously declared in" names the other declaration's file and line; a builtin has none.

use crate::parser::ast::visit::{walk_nodes, walk_nodes_mut, Node, NodeMut};
use crate::parser::ast::{Program, Stmt, StmtKind};
use crate::span::Span;

/// Diagnostics that name a builtin declared again, with php's noun for it.
const BUILTIN_PREFIXES: &[(&str, &str)] = &[
    ("Cannot redeclare built-in SPL class: ", "class"),
    ("Cannot redeclare built-in SPL exception: ", "class"),
    ("Cannot redeclare built-in class: ", "class"),
    ("Cannot redeclare built-in type: ", "class"),
    ("Cannot redeclare built-in interface: ", "interface"),
    ("Cannot redeclare built-in function: ", "function"),
];

/// Diagnostics that name a user declaration made twice.
const DUPLICATE_PREFIXES: &[&str] = &[
    "Duplicate function declaration: ",
    "Duplicate class declaration: ",
    "Duplicate class or enum declaration: ",
    "Duplicate interface declaration: ",
    "Duplicate enum declaration: ",
    "Duplicate trait declaration: ",
];

/// Returns the position of the fragment declaration `message` refuses and the fatal php displays
/// there, or `None` when `message` is not about a name a fragment declares again.
pub(super) fn fatal_for(program: &Program, ids: &[u32], message: &str) -> Option<(Span, String)> {
    let builtin = BUILTIN_PREFIXES
        .iter()
        .find_map(|(prefix, noun)| message.strip_prefix(prefix).map(|name| (name, *noun)));
    let (name, functions_only) = match builtin {
        Some((name, noun)) => (name, noun == "function"),
        None => {
            let name = DUPLICATE_PREFIXES.iter().find_map(|prefix| message.strip_prefix(prefix))?;
            (name, message.starts_with("Duplicate function"))
        }
    };
    let name = name.trim_start_matches('\\');
    let declarations = declarations_of(program, name, functions_only);
    // The one that fails is the fragment's; the other one, if any, is what it collides with.
    let position = declarations.iter().rposition(|found| ids.contains(&found.span.source_id()))?;
    let failing = &declarations[position];
    let previous = declarations.iter().enumerate().find(|(index, _)| *index != position);
    let file = failing.span.source_path()?;
    let line = failing.span.line;
    let shown = if functions_only { format!("{name}()") } else { name.to_string() };
    let noun = builtin.map_or(failing.noun, |(_, noun)| noun);
    let mut fatal = format!("Fatal error: Cannot redeclare {noun} {shown}");
    if let Some((_, previous)) = previous {
        // A declaration outside every fragment is in the file the outermost `eval` stands in.
        let previous_file = previous.span.source_path().or_else(|| {
            file.split_once('(').map(|(path, _)| path.to_string())
        })?;
        fatal.push_str(&format!(" (previously declared in {previous_file}:{})", previous.span.line));
    }
    fatal.push_str(&format!(" in {file} on line {line}\n"));
    Some((failing.span, fatal))
}

/// One declaration of the name being looked for.
struct Declaration {
    /// Where the declaring statement starts.
    span: Span,
    /// The word php uses for what it declares.
    noun: &'static str,
}

/// The statements of `program` declaring `name`, in source order.
fn declarations_of(program: &Program, name: &str, functions_only: bool) -> Vec<Declaration> {
    let mut found = Vec::new();
    walk_nodes(program, &mut |node| {
        let Node::Stmt(stmt) = node else { return };
        let Some((declared, noun)) = declared_name(stmt) else { return };
        if (noun == "function") == functions_only
            && declared.trim_start_matches('\\').eq_ignore_ascii_case(name)
        {
            found.push(Declaration { span: stmt.span, noun });
        }
    });
    found
}

/// The name `stmt` declares and php's noun for it.
fn declared_name(stmt: &Stmt) -> Option<(&str, &'static str)> {
    match &stmt.kind {
        StmtKind::FunctionDecl { name, .. } => Some((name.as_str(), "function")),
        StmtKind::ClassDecl { name, .. } => Some((name.as_str(), "class")),
        StmtKind::InterfaceDecl { name, .. } => Some((name.as_str(), "interface")),
        StmtKind::TraitDecl { name, .. } => Some((name.as_str(), "trait")),
        StmtKind::EnumDecl { name, .. } => Some((name.as_str(), "enum")),
        _ => None,
    }
}

/// Replaces the declaration starting at `span` by the uncatchable fatal `message`.
pub(super) fn replace_with_fatal(program: &mut Program, span: Span, message: &str) -> bool {
    use crate::synthetic_class::{e_call, e_str, s_expr};
    let mut replaced = false;
    walk_nodes_mut(program, &mut |node| {
        let NodeMut::Stmt(stmt) = node else { return };
        if stmt.span != span || declared_name(stmt).is_none() {
            return;
        }
        let mut call = e_call("__elephc_compile_fatal", vec![e_str(message)]);
        call.span = span;
        let mut fatal = s_expr(call);
        fatal.span = span;
        fatal.source_mode = stmt.source_mode;
        fatal.strict_types = stmt.strict_types;
        *stmt = fatal;
        replaced = true;
    });
    replaced
}
