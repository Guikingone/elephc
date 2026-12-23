//! Purpose:
//! Unit tests for the declared-handler interception rewrite.
//!
//! Called from:
//! - `cargo test` through Rust's test harness (library unit tests).
//!
//! Key details:
//! - The rewrite is exercised on the name-resolved program, as the pipeline does.

use super::*;

/// Parses a fixture program.
fn parse(source: &str) -> Program {
    let tokens = crate::lexer::tokenize(source).expect("fixture tokenizes");
    crate::parser::parse(&tokens).expect("fixture parses")
}

/// A handler spelling splits into class and method and tolerates a leading separator.
#[test]
fn handler_spec_splits_class_and_method() {
    let spec = HandlerSpec::parse("\\App\\Runner::run");
    assert_eq!((spec.class.as_str(), spec.method.as_str()), ("App\\Runner", "run"));
}

/// Only the declared method of the declared interface's implementors, direct or inherited
/// through another interface, gets the prologue.
#[test]
fn prologue_lands_on_implementors_only() {
    let source = "<?php namespace Vendor\\Contracts { interface RunnerInterface { public function run(): int; } }
        namespace App {
            use Vendor\\Contracts\\RunnerInterface;
            interface Sub extends RunnerInterface {}
            final class A implements RunnerInterface { public function run(): int { return 1; } }
            final class B implements Sub { public function run(): int { return 2; } }
            final class C { public function run(): int { return 3; } }
        }";
    let mut program = parse(source);
    let spec = HandlerSpec::parse("Vendor\\Contracts\\RunnerInterface::run");
    program.extend(declarations(false, &spec));
    let resolved = crate::name_resolver::resolve(program).expect("resolves");
    let rewritten = intercept_calls(resolved, &spec).expect("intercepts");
    let mut guarded = Vec::new();
    walk_nodes(&rewritten, &mut |node| {
        if let Node::Stmt(Stmt { kind: StmtKind::ClassDecl { name, methods, .. }, .. }) = node {
            for method in methods.iter().filter(|m| m.name == "run") {
                guarded.push((name.clone(), matches!(method.body.first().map(|s| &s.kind), Some(StmtKind::If { .. }))));
            }
        }
    });
    guarded.sort();
    assert_eq!(
        guarded,
        [("App\\A".to_string(), true), ("App\\B".to_string(), true), ("App\\C".to_string(), false)]
    );
}

/// Without the injected declarations the rewrite leaves the program untouched.
#[test]
fn rewrite_needs_the_injected_declarations() {
    let program = parse("<?php class A { public function run(): int { return 1; } }");
    let before = format!("{:?}", program.len());
    assert_eq!(format!("{:?}", intercept_calls(program, &HandlerSpec::parse("X::run")).expect("intercepts").len()), before);
}

/// Counts the statements of `handle()` that build `$_ENV` by a binary operation (a fresh array per
/// request): the boot template must be assigned as it stands, sharing one array copy-on-write.
#[test]
fn handle_assigns_the_boot_env_template_without_rebuilding_it() {
    let program = declarations(true, &HandlerSpec::parse("Runner::run"));
    let (mut assignments, mut rebuilt) = (0, 0);
    walk_nodes(&program, &mut |node| {
        if let Node::Stmt(Stmt { kind: StmtKind::ClassDecl { methods, .. }, .. }) = node {
            for method in methods.iter().filter(|method| method.name == "handle") {
                walk_nodes(&method.body, &mut |node| {
                    if let Node::Stmt(Stmt { kind: StmtKind::Assign { name, value }, .. }) = node {
                        if name == "_ENV" {
                            assignments += 1;
                            rebuilt += usize::from(matches!(
                                value.kind,
                                crate::parser::ast::ExprKind::BinaryOp { .. }
                            ));
                        }
                    }
                });
            }
        }
    });
    assert_eq!((assignments, rebuilt), (1, 0));
}
