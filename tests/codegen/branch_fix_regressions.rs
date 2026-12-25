//! Purpose:
//! Regression tests for fixes of this branch that no existing test would catch.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output is php's. The date and runtime tests observe compile cost and
//!   determinism, which no program output shows.

use crate::support::*;

/// Verifies `assert()` describes a unary plus as written, not as the `* 1` it parses to.
#[test]
fn test_assert_message_exports_a_unary_plus() {
    let out = compile_and_run(
        r#"<?php
$x = 1;
try { assert(+$x > 5); } catch (AssertionError $e) { echo $e->getMessage(); }
"#,
    );
    assert_eq!(out, "assert(+$x > 5)");
}

/// Verifies rebinding a property by reference leaves an earlier alias on its old cell.
#[test]
fn test_rebinding_a_property_reference_detaches_the_old_alias() {
    let out = compile_and_run(
        r#"<?php
class Box { public $p; }
function t(): void {
    $o = new Box; $a = 1; $b = 2;
    $o->p =& $a; $old =& $o->p; $o->p =& $b; $b = 3;
    echo $old, $o->p, $a, "|";
    $old = 9; echo $a, $o->p;
}
t();
"#,
    );
    assert_eq!(out, "131|93");
}

/// Verifies a program that only needs the eval bridge, naming no date symbol, does not lower
/// the date factory aliases, which cost compile time and size.
#[test]
fn test_bridge_without_date_names_lowers_no_date_factory_alias() {
    for source in [
        "<?php\nspl_autoload_register(function (string $c): void {});\n",
        "<?php\neval('function f() { return 1; } echo f();');\n",
    ] {
        let dir = make_cli_test_dir("elephc_date_alias_cost");
        let php_path = dir.join("main.php");
        std::fs::write(&php_path, source).unwrap();
        let output = elephc_cli_command(&dir)
            .args(["--with-eval", "--emit-ir"])
            .arg(&php_path)
            .output()
            .expect("failed to run elephc CLI with --emit-ir");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let ir = String::from_utf8_lossy(&output.stdout);
        assert!(ir.contains("function "), "expected an IR dump for {source}");
        assert!(
            !ir.contains("function DateTime::createFromFormat")
                && !ir.contains("function DateTimeImmutable::createFromFormat"),
            "date factory aliases lowered for {source}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Verifies generating the runtime twice in one process gives the same text, which the
/// runtime object cache keys on.
#[test]
fn test_runtime_assembly_is_identical_across_generations() {
    let first = elephc::codegen::generate_runtime(1 << 20, target());
    let second = elephc::codegen::generate_runtime(1 << 20, target());
    let differing = first.lines().zip(second.lines()).find(|(a, b)| a != b);
    assert!(first == second, "runtime assembly differs: {differing:?}");
}
