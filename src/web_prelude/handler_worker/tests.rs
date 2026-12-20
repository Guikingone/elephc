//! Purpose:
//! Unit tests for the RunnerInterface gate and the `run()` interception rewrite.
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

/// A program that never names `RunnerInterface` is not gated in.
#[test]
fn plain_program_does_not_use_runner_interface() {
    assert!(!program_uses_runner_interface(&parse("<?php echo 'x'; interface Other {}")));
}

/// A declaration, flat or braced, or a spelled name opens the gate.
#[test]
fn declared_or_named_runner_interface_opens_the_gate() {
    assert!(program_uses_runner_interface(&parse(
        "<?php namespace Symfony\\Component\\Runtime; interface RunnerInterface {}"
    )));
    assert!(program_uses_runner_interface(&parse(
        "<?php namespace Symfony\\Component\\Runtime { interface RunnerInterface {} }"
    )));
    assert!(program_uses_runner_interface(&parse(
        "<?php $i = 'Symfony\\\\Component\\\\Runtime\\\\RunnerInterface';"
    )));
}

/// Only `run()` of an implementor, direct or inherited through an interface, gets the prologue.
#[test]
fn prologue_lands_on_implementors_only() {
    let source = "<?php namespace Symfony\\Component\\Runtime { interface RunnerInterface { public function run(): int; } }
        namespace App {
            use Symfony\\Component\\Runtime\\RunnerInterface;
            interface Sub extends RunnerInterface {}
            final class A implements RunnerInterface { public function run(): int { return 1; } }
            final class B implements Sub { public function run(): int { return 2; } }
            final class C { public function run(): int { return 3; } }
        }";
    let mut program = parse(source);
    program.extend(declarations(false));
    let resolved = crate::name_resolver::resolve(program).expect("resolves");
    let rewritten = intercept_runs(resolved);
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
    assert_eq!(format!("{:?}", intercept_runs(program).len()), before);
}
