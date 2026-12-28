//! Purpose:
//! Serves the compiled entry script's returned closure to the runtime's self-include without
//! re-executing the entry through the interpreter.
//!
//! Called from:
//! - `crate::pipeline::compile`, after include resolution and before any compiler prelude.
//!
//! Key details:
//! - Symfony Runtime's `autoload_runtime.php` does `$app = require $_SERVER['SCRIPT_FILENAME'];`.
//!   The compiled entry already executed its top level, but that nested include is value-producing,
//!   so the compiler-included skip does not apply and the interpreter re-runs `public/index.php`.
//! - The entry's shape is a compiled `require_once autoload_runtime.php;` (a no-op on the second
//!   pass) followed by `return static function (...) { ... };`. This module appends a synthetic
//!   function that returns a clone of that capture-less closure. The pipeline registers it as the
//!   include unit for the canonical entry path, so the runtime's existing include-unit dispatch
//!   calls it and receives the closure directly.
//! - Only a trailing top-level `return` of a closure is eligible. The statements before it that do
//!   nothing the second time (`use`, `require_once`, the resolver's declaration block, a read-only
//!   guard that throws) are left out; php runs the others again, so the function starts with a copy
//!   of them (`second_pass`), over the global variables the entry itself uses. An entry that
//!   declares a function or a class is left alone: php's second pass would redeclare it. Web and
//!   CLI entries alike: `public/index.php` and `bin/console` are both this shape.
//! - Checker and lowering records are keyed by span, so the copied statements get spans of a source
//!   identity of their own, registered for the same file.

use std::collections::BTreeSet;

use crate::names::Name;
use crate::parser::ast::visit::{walk_nodes, walk_nodes_mut, Node, NodeMut};
use crate::parser::ast::{Expr, ExprKind, Program, Stmt, StmtKind, TypeExpr};
use crate::span::Span;

/// Name of the synthetic function that returns the entry's closure.
pub(crate) const ENTRY_RETURN_FUNCTION: &str = "__elephc_entry_return_closure";

/// Appends the synthetic entry-return function when the entry, the file `path`, ends with the
/// return of a closure.
///
/// Returns the program and whether the function was injected. The original `return` statement is
/// left in place: the entry's own execution keeps its shape, and only the runtime self-include is
/// served by the synthetic unit.
pub(crate) fn inject(program: Program, path: &str) -> (Program, bool) {
    if std::env::var_os("ELEPHC_ENTRY_RETURN_DEBUG").is_some() {
        for (index, statement) in program.iter().enumerate() {
            let kind = match &statement.kind {
                StmtKind::UseDecl { .. } => "use",
                StmtKind::Include { once: true, .. } => "include_once",
                StmtKind::IncludeOnceGuard { .. } => "guard",
                StmtKind::Return(_) => "return",
                StmtKind::NamespaceBlock { .. } => "namespace_block",
                StmtKind::Synthetic(_) => "synthetic",
                _ => "other",
            };
            eprintln!("entry-return debug {index}: {kind}");
        }
    }
    if program.iter().any(|statement| {
        matches!(
            &statement.kind,
            StmtKind::FunctionDecl { name, .. }
                if crate::names::php_symbol_key(name.trim_start_matches('\\'))
                    == crate::names::php_symbol_key(ENTRY_RETURN_FUNCTION)
        )
    }) {
        return (program, false);
    }
    let Some((return_index, return_statement)) = program.iter().enumerate().rev().find(|(_, statement)| {
        matches!(
            &statement.kind,
            StmtKind::Return(Some(expr)) if matches!(&expr.kind, ExprKind::Closure { .. })
        )
    }) else {
        return (program, false);
    };
    // The nested include runs the entry's top-level statements again. A `require_once` guard is a
    // no-op once the file ran, and `use` binds nothing at run time; the rest has to run.
    let again = program[..return_index].iter().filter(|statement| {
        !(matches!(
            &statement.kind,
            StmtKind::UseDecl { .. }
                | StmtKind::Include { once: true, .. }
                // The resolver has already inlined a resolved `require_once` into its guard by
                // the time this runs; a second execution of the guard skips the body.
                | StmtKind::IncludeOnceGuard { .. }
        ) || is_empty_declare(statement)
            || declares_only(statement)
            || is_passed_guard(statement))
    });
    let Some(mut body) = second_pass(again.cloned().collect(), return_statement, &program, path) else {
        return (program, false);
    };
    body.push(return_statement.clone());
    let mut function = return_statement.clone();
    function.kind = StmtKind::FunctionDecl {
        type_params: Vec::new(),
        name: ENTRY_RETURN_FUNCTION.to_string(),
        params: Vec::new(),
        param_attributes: Vec::new(),
        variadic: None,
        variadic_by_ref: false,
        variadic_type: None,
        // Untyped would infer `callable`; the include-unit caller consumes the include's value as
        // a boxed Mixed cell, so force the boxing at this function's return.
        return_type: Some(TypeExpr::Named(Name::unqualified("mixed"))),
        by_ref_return: false,
        body,
    };
    let mut program = program;
    // BEFORE the top-level return: the optimizer treats statements after a top-level `return` as
    // unreachable and dropped the synthetic function, even though php declares a function after
    // that return at compile time.
    program.insert(return_index, function);
    (program, true)
}

/// The entry's statements php runs again when the entry is included, ready for the function that
/// answers that include: the variables they and the returned closure use are the entry's globals,
/// and their spans are their own. `None` when the function could not stand for the second pass:
/// a statement that declares something, a bare `return`, or a closure over a variable these
/// statements do not mention.
fn second_pass(
    mut statements: Vec<Stmt>,
    returned: &Stmt,
    program: &Program,
    path: &str,
) -> Option<Vec<Stmt>> {
    let StmtKind::Return(Some(closure)) = &returned.kind else { return None };
    let ExprKind::Closure { captures, capture_refs, .. } = &closure.kind else { return None };
    let mut runs = true;
    walk_nodes(&statements, &mut |node| {
        if let Node::Stmt(statement) = node {
            runs &= !matches!(
                &statement.kind,
                StmtKind::ClassDecl { .. }
                    | StmtKind::InterfaceDecl { .. }
                    | StmtKind::TraitDecl { .. }
                    | StmtKind::EnumDecl { .. }
                    | StmtKind::FunctionDecl { .. }
                    | StmtKind::FunctionVariantGroup { .. }
                    | StmtKind::FunctionVariantMark { .. }
                    | StmtKind::PackedClassDecl { .. }
                    | StmtKind::ExternFunctionDecl { .. }
                    | StmtKind::ExternClassDecl { .. }
                    | StmtKind::ExternGlobalDecl { .. }
                    | StmtKind::NamespaceDecl { .. }
                    | StmtKind::NamespaceBlock { .. }
                    | StmtKind::Global { .. }
                    | StmtKind::StaticVar { .. }
                    | StmtKind::Return(None)
            );
        }
    });
    let spelled = entry_variables(&statements);
    if !runs || captures.iter().chain(capture_refs).any(|name| !spelled.contains(name)) {
        return None;
    }
    if statements.is_empty() {
        return Some(statements);
    }
    let source = Span::fresh_source_id();
    Span::register_source_path(source, path);
    let own = |span: &mut Span| {
        if span.is_from_source() {
            *span = Span::new_in_source(span.source_line(), span.col, source);
        } else if *span != Span::dummy() {
            *span = Span::synthetic();
        }
    };
    walk_nodes_mut(&mut statements, &mut |node| match node {
        NodeMut::Stmt(statement) => own(&mut statement.span),
        NodeMut::Expr(expr) => own(&mut expr.span),
    });
    // `global $x` creates `$x`, and a variable nothing sets keeps php's "Undefined variable".
    let set = set_variables(&crate::global_decls::top_level_code(program));
    let vars = spelled.into_iter().filter(|name| set.contains(name)).collect::<Vec<_>>();
    if !vars.is_empty() {
        statements.insert(0, Stmt::new(StmtKind::Global { vars }, Span::dummy()));
    }
    Some(statements)
}

/// The variables of the entry's scope that `statements` spell: a closure's body has its own, and
/// contributes the ones it captures.
fn entry_variables(statements: &[Stmt]) -> BTreeSet<String> {
    let mut outer = statements.to_vec();
    walk_nodes_mut(&mut outer, &mut |node| {
        if let NodeMut::Expr(Expr { kind: ExprKind::Closure { body, .. }, .. }) = node {
            body.clear();
        }
    });
    let usage = crate::prelude_prune::usage::collect(&outer);
    usage
        .variables
        .into_iter()
        .chain(usage.storage_variables)
        .filter(|name| {
            name != "this"
                && !crate::names::is_generated_local_name(name)
                && !crate::globals_array::is_alias(name)
                && !crate::superglobals::is_superglobal(name)
        })
        .collect()
}

/// The variables `statements` may set: those a statement or `++` stores to, assigned in an
/// expression, or passed to a call (whose parameter may be a reference), and the two php sets.
fn set_variables(statements: &[Stmt]) -> BTreeSet<String> {
    let mut names = BTreeSet::from(["argc".to_string(), "argv".to_string()]);
    names.extend(crate::prelude_prune::usage::collect(statements).storage_variables);
    let mut root = |mut place: &Expr| loop {
        match &place.kind {
            ExprKind::Variable(name) => {
                names.insert(name.clone());
                break;
            }
            ExprKind::ArrayAccess { array: inner, .. }
            | ExprKind::PropertyAccess { object: inner, .. }
            | ExprKind::NamedArg { value: inner, .. }
            | ExprKind::Spread(inner)
            | ExprKind::ArrayReference(inner) => place = inner,
            _ => break,
        }
    };
    walk_nodes(statements, &mut |node| match node {
        Node::Stmt(Stmt { kind: StmtKind::NestedArrayAssign { target, .. }, .. }) => root(target),
        Node::Expr(Expr { kind: ExprKind::Assignment { target, .. }, .. })
        | Node::Expr(Expr { kind: ExprKind::ArrayReference(target), .. }) => root(target),
        Node::Expr(expr) => match &expr.kind {
            ExprKind::FunctionCall { args, .. }
            | ExprKind::ClosureCall { args, .. }
            | ExprKind::ExprCall { args, .. }
            | ExprKind::NewObject { args, .. }
            | ExprKind::NewDynamic { args, .. }
            | ExprKind::NewDynamicObject { args, .. }
            | ExprKind::MethodCall { args, .. }
            | ExprKind::NullsafeMethodCall { args, .. }
            | ExprKind::StaticMethodCall { args, .. } => args.iter().for_each(&mut root),
            _ => {}
        },
        _ => {}
    });
    names
}

/// Whether `statement` is `if (<read-only condition>) { throw ...; }` with no other branch.
///
/// `bin/console` opens with two of them (`if (!is_dir(dirname(__DIR__).'/vendor')) { throw ... }`).
/// The runtime's self-include happens AFTER the first pass went through them, so their condition
/// was false; evaluated again over the same paths it is false again, and the statement does
/// nothing. The body must be unable to complete normally, so that a condition that WAS true could
/// not have let the first pass continue either.
fn is_passed_guard(statement: &crate::parser::ast::Stmt) -> bool {
    let StmtKind::If {
        condition,
        then_body,
        elseif_clauses,
        else_body,
    } = &statement.kind
    else {
        return false;
    };
    elseif_clauses.is_empty()
        && else_body.is_none()
        && !then_body.is_empty()
        && then_body.iter().all(|statement| matches!(statement.kind, StmtKind::Throw(_)))
        && is_read_only(condition)
}

/// Whether evaluating `expr` twice gives the same value and changes nothing: literals, constants
/// and operators over them, and calls to builtins that only inspect the filesystem or the engine.
/// No builtin that can autoload (`class_exists`) or write is admitted.
fn is_read_only(expr: &crate::parser::ast::Expr) -> bool {
    const READ_ONLY_FUNCTIONS: &[&str] = &[
        "is_dir",
        "is_file",
        "is_link",
        "is_readable",
        "file_exists",
        "dirname",
        "basename",
        "defined",
        "extension_loaded",
        "function_exists",
        "version_compare",
    ];
    match &expr.kind {
        ExprKind::StringLiteral(_)
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral(_)
        | ExprKind::BoolLiteral(_)
        | ExprKind::Null
        | ExprKind::ConstRef(_) => true,
        ExprKind::Not(inner) => is_read_only(inner),
        ExprKind::BinaryOp { left, right, .. } => is_read_only(left) && is_read_only(right),
        ExprKind::FunctionCall { name, args } => {
            let key = crate::names::php_symbol_key(name.as_str().trim_start_matches('\\'));
            READ_ONLY_FUNCTIONS.contains(&key.as_str()) && args.iter().all(is_read_only)
        }
        _ => false,
    }
}

/// A body-less `declare(strict_types=1);` of a compiled file: the parser keeps it as an empty
/// synthetic group (the directive already shaped the file's checks), so a second pass does nothing.
fn is_empty_declare(statement: &crate::parser::ast::Stmt) -> bool {
    matches!(&statement.kind, StmtKind::Synthetic(body) if body.is_empty())
}

/// Whether `statement` is the block the resolver prepends with the declarations of the files the
/// entry includes (`resolver::resolve`), an `opcache.preload` graph's among them.
///
/// Those declarations belong to other files: php binds them when THEY are compiled, so a second
/// pass over the entry does not run them. A declaration written in the entry itself is not in
/// this block and still disqualifies the shape (php's second pass would redeclare it).
fn declares_only(statement: &crate::parser::ast::Stmt) -> bool {
    fn declaration(statement: &crate::parser::ast::Stmt) -> bool {
        match &statement.kind {
            StmtKind::ClassDecl { .. }
            | StmtKind::InterfaceDecl { .. }
            | StmtKind::TraitDecl { .. }
            | StmtKind::EnumDecl { .. }
            | StmtKind::FunctionDecl { .. }
            | StmtKind::PackedClassDecl { .. }
            | StmtKind::ExternFunctionDecl { .. }
            | StmtKind::ExternClassDecl { .. }
            | StmtKind::ExternGlobalDecl { .. }
            // The resolver names each function an included file declares through a variant group,
            // even when a single file declares it.
            | StmtKind::FunctionVariantGroup { .. }
            | StmtKind::NamespaceDecl { .. }
            | StmtKind::UseDecl { .. } => true,
            StmtKind::NamespaceBlock { body, .. } | StmtKind::Synthetic(body) => {
                body.iter().all(declaration)
            }
            _ => false,
        }
    }
    matches!(&statement.kind, StmtKind::NamespaceBlock { name: None, body } if body.iter().all(declaration))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Path the fixtures' copied statements are filed under.
    const ENTRY: &str = "/app/entry.php";

    /// Parses a small entry fixture.
    fn parse(source: &str) -> Program {
        let tokens = crate::lexer::tokenize(source).expect("fixture must tokenize");
        crate::parser::parse(&tokens).expect("fixture must parse")
    }

    /// A `require_once` + trailing capture-less closure is the Symfony Runtime entry shape; the
    /// synthetic function is inserted before the return (the optimizer drops statements after a
    /// top-level return).
    #[test]
    fn injects_before_the_return_for_an_idempotent_prefix() {
        let program = parse(
            "<?php\nrequire_once __DIR__.'/vendor/runtime.php';\nreturn static function (array $context) { return $context; };",
        );
        let (program, injected) = inject(program, ENTRY);
        assert!(injected);
        let function_index = program
            .iter()
            .position(|statement| {
                matches!(
                    &statement.kind,
                    StmtKind::FunctionDecl { name, .. } if name == ENTRY_RETURN_FUNCTION
                )
            })
            .expect("synthetic function");
        let return_index = program
            .iter()
            .rposition(|statement| matches!(&statement.kind, StmtKind::Return(Some(_))))
            .expect("entry return");
        assert!(function_index < return_index, "function must precede the return");
        let StmtKind::FunctionDecl { body, return_type, .. } = &program[function_index].kind else {
            unreachable!()
        };
        assert!(matches!(return_type, Some(TypeExpr::Named(name)) if name.as_str() == "mixed"));
        assert!(matches!(body.as_slice(), [statement] if matches!(&statement.kind, StmtKind::Return(Some(expr)) if matches!(expr.kind, ExprKind::Closure { .. }))));
    }

    /// The resolver prepends the declarations of included files (an `opcache.preload` graph) as
    /// one unnamed block; php does not re-run them on the entry's second pass, so the shape stays
    /// eligible. Without this, every `--web` build with a preload lost the unit, and a
    /// no-interpreter binary refused the runtime's self-include of the entry on every request.
    #[test]
    fn injects_after_the_resolver_declaration_prelude() {
        let mut program = parse(
            "<?php\nrequire_once __DIR__.'/vendor/runtime.php';\nreturn static function (array $context) { return $context; };",
        );
        let prelude = parse("<?php\nnamespace { class PreloadedHelper {} function preloaded_fn() {} }");
        program.splice(0..0, prelude);
        let (_, injected) = inject(program, ENTRY);
        assert!(injected);
    }

    /// The resolver publishes a function an included file declares through a variant group, and
    /// groups declarations in synthetic statements; neither runs on the entry's second pass.
    /// Without this, one unguarded function in an autoloaded file (Symfony Demo's dev
    /// dependencies) left the entry without a unit and every web request ended the worker.
    #[test]
    fn injects_after_a_prelude_with_function_variants() {
        let mut program = parse(
            "<?php\nrequire_once __DIR__.'/vendor/runtime.php';\nreturn static function (array $context) { return $context; };",
        );
        let mut prelude = parse("<?php\nnamespace { function variant_fn() {} }");
        let StmtKind::NamespaceBlock { body, .. } = &mut prelude[0].kind else {
            panic!("a braced namespace parses to a block")
        };
        let mut grouped = body[0].clone();
        let mut published = body[0].clone();
        published.kind = StmtKind::FunctionVariantGroup {
            name: "variant_fn".to_string(),
            variants: vec!["__elephc_include_variant_0_variant_fn".to_string()],
        };
        grouped.kind = StmtKind::Synthetic(std::mem::take(body));
        body.extend([grouped, published]);
        program.splice(0..0, prelude);
        let (_, injected) = inject(program, ENTRY);
        assert!(injected);
    }

    /// Code that runs inside the resolver's block still disqualifies the entry.
    #[test]
    fn skips_a_prelude_block_with_run_time_code() {
        let program = parse(
            "<?php\nnamespace { function f() {} echo 'x'; }\nnamespace { return static function () { return 1; }; }",
        );
        assert!(!declares_only(&program[0]));
    }

    /// A declaration written in the entry itself would be redeclared by php's second pass.
    #[test]
    fn skips_an_entry_that_declares_a_class_itself() {
        let program = parse("<?php\nclass Own {}\nreturn static function () { return 1; };");
        let (_, injected) = inject(program, ENTRY);
        assert!(!injected);
    }

    /// `bin/console`'s shape: read-only guards that throw sit before the runtime require. The
    /// first pass went through them, so the self-include's second pass does nothing there either.
    #[test]
    fn injects_after_read_only_throwing_guards() {
        let program = parse(
            "<?php\nif (!is_dir(dirname('/app/bin').'/vendor')) {\n    throw new LogicException('missing');\n}\nrequire_once '/app/vendor/autoload_runtime.php';\nreturn function (array $context) { return $context; };",
        );
        let (_, injected) = inject(program, ENTRY);
        assert!(injected);
    }

    /// The body of the injected function, for an entry that takes one.
    fn unit_body(source: &str) -> Option<Vec<Stmt>> {
        let (program, injected) = inject(parse(source), ENTRY);
        let body = program.into_iter().find_map(|statement| match statement.kind {
            StmtKind::FunctionDecl { name, body, .. } if name == ENTRY_RETURN_FUNCTION => Some(body),
            _ => None,
        });
        assert_eq!(injected, body.is_some(), "{source}");
        body
    }

    /// php runs the entry's own statements again when the runtime includes the entry: the unit
    /// runs a copy of them, in spans that are not the originals', before it returns the closure.
    #[test]
    fn copies_the_statements_that_run_again() {
        for source in [
            "<?php\necho 'x';\nreturn static function () { return 1; };",
            "<?php\nif (!is_dir('/app/vendor')) {\n    echo 'warn';\n}\nreturn function () { return 1; };",
            "<?php\nif (!class_exists('Foo')) {\n    throw new LogicException('missing');\n}\nreturn function () { return 1; };",
        ] {
            let original = parse(source);
            let body = unit_body(source).unwrap_or_else(|| panic!("{source}"));
            assert_eq!(body.len(), 2, "{source}");
            assert_eq!(body[0].span.source_line(), original[0].span.source_line());
            assert_ne!(body[0].span, original[0].span, "{source}");
            assert_eq!(body[0].span.source_path().as_deref(), Some(ENTRY));
        }
    }

    /// The entry's variables are globals; those of a closure's body are its own.
    #[test]
    fn binds_the_entry_variables_the_second_pass_uses() {
        let body = unit_body(
            "<?php\n$debug = $argc > 1;\n$log = function ($line) { $own = $line; return $own; };\necho $nope;\nreturn function () use ($debug) { return $debug; };",
        )
        .expect("the capture is assigned by the second pass");
        let StmtKind::Global { vars } = &body[0].kind else { panic!("{:?}", body[0].kind) };
        assert!(vars.contains(&"debug".to_string()) && vars.contains(&"log".to_string()), "{vars:?}");
        assert!(!vars.contains(&"nope".to_string()), "{vars:?}");
        assert!(!vars.contains(&"own".to_string()) && !vars.contains(&"line".to_string()), "{vars:?}");
    }

    /// A closure over a variable the entry's statements never mention cannot be rebuilt.
    #[test]
    fn skips_a_closure_over_an_unknown_variable() {
        assert!(unit_body("<?php\nreturn static function () use ($undefined) { return 1; };").is_none());
    }

    /// A bare `return` makes the include answer null, which the copy cannot express.
    #[test]
    fn skips_an_entry_with_a_bare_return() {
        assert!(unit_body("<?php\nif ($argc > 9) {\n    return;\n}\nreturn function () { return 1; };").is_none());
    }

    /// A user function with the synthetic name keeps its meaning; the optimization is skipped.
    #[test]
    fn skips_when_the_synthetic_name_is_taken() {
        let program = parse(
            "<?php\nfunction __elephc_entry_return_closure() { return 1; }\nrequire_once __DIR__.'/r.php';\nreturn static function () { return 1; };",
        );
        let (_, injected) = inject(program, ENTRY);
        assert!(!injected);
    }
}

#[cfg(test)]
mod shape_debug {
    use super::*;

    /// Path the fixtures' copied statements are filed under.
    const ENTRY: &str = "/app/entry.php";

    #[test]
    fn injects_for_the_symfony_entry_shape() {
        let program = parse_entry();
        for (index, statement) in program.iter().enumerate() {
            eprintln!("{index}: {:?}", statement.kind);
        }
        let (_, injected) = inject(program, ENTRY);
        assert!(injected, "the Symfony entry shape must be eligible");
    }

    /// The entry shape of an app that declares `strict_types` and returns an arrow function
    /// (`declare(strict_types=1);` leaves an empty synthetic group before the `require_once`).
    #[test]
    fn injects_for_a_strict_types_arrow_function_entry() {
        let source = "<?php\n\ndeclare(strict_types=1);\n\nuse App\\Kernel;\n\nrequire_once __DIR__.'/../vendor/autoload_runtime.php';\n\nreturn static fn (array $context): Kernel => new Kernel($context['APP_ENV'], (bool) $context['APP_DEBUG']);\n";
        let tokens = crate::lexer::tokenize(source).expect("tokenize");
        let program = crate::parser::parse(&tokens).expect("parse");
        let (_, injected) = inject(program, ENTRY);
        assert!(injected, "a strict_types declare and an arrow function must stay eligible");
    }

    fn parse_entry() -> Program {
        let source = "<?php\n\nuse App\\Kernel;\n\nrequire_once dirname(__DIR__).'/vendor/autoload_runtime.php';\n\nreturn static function (array $context) {\n    return new Kernel($context['APP_ENV'], (bool) $context['APP_DEBUG']);\n};\n";
        let tokens = crate::lexer::tokenize(source).expect("tokenize");
        crate::parser::parse(&tokens).expect("parse")
    }
}
