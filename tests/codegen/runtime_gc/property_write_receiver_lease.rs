//! Purpose:
//! Regression tests for a property write whose receiver is borrowed while the right-hand side
//! raises a warning that a user error handler turns into a free of the receiver's last owner.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime property_write_receiver_lease` through Rust's harness.
//!
//! Key details:
//! - The handler runs `$o = null` and allocates over the freed block (`--heap-debug` poisons it);
//!   the write must land in the still-held object, never in whatever reused the block.
//! - php 8.5 itself crashes on these programs, so the expectation is the defined behaviour: the
//!   handler line, `NULL` for the dropped global, and a clean heap.

use crate::support::*;

/// Runs one fixture under heap diagnostics and compares stdout with the expected text.
fn check_write_lease(source: &str, expected: &str) {
    let output = compile_and_run_with_heap_debug(source);
    assert!(output.success, "program failed: {:?} {}", output.status, output.stderr);
    assert_eq!(output.stdout, expected, "stderr: {}", output.stderr);
    assert!(
        output.stderr.contains("HEAP DEBUG: leak summary: clean"),
        "the write receiver lease must be released: {}", output.stderr
    );
}

/// Compound assignment on an undefined property whose warning frees the receiver.
#[test]
fn test_property_write_receiver_lease_compound_assign_undefined_property() {
    let source = r#"<?php
set_error_handler(function ($no, $msg) { global $o; $o = null; $x = []; for ($i=0;$i<6;$i++) $x[] = str_repeat("J", 40); $GLOBALS['keep'][] = $x; echo "H: ", $msg, "\n"; return true; });
$o = new stdClass; $o->p = str_repeat("p", 40);
$o->q .= str_repeat("t", 40);
var_dump($o);
restore_error_handler();
echo "ok\n";
"#;
    check_write_lease(source, "H: Undefined property: stdClass::$q\nNULL\nok\n");
}

/// `++`, array-element compound assignment and plain reads while the handler frees the receiver.
#[test]
fn test_property_write_receiver_lease_increment_dim_and_reads() {
    let source = r#"<?php
class P { public $p = 1; }
set_error_handler(function ($no, $msg) { global $o; $o = null; $x = []; for ($i=0;$i<6;$i++) $x[] = str_repeat("J", 40); $GLOBALS['keep'][] = $x; echo "H: ", $msg, "\n"; return true; });
$o = new stdClass; $o->p = str_repeat("p", 40);
$o->cnt++;
var_dump($o);
$o = new stdClass; $o->arr = [1];
$o->arr[5] .= "x";
var_dump($o);
$o = new stdClass;
$v = $o->nope ?? "d"; $w = $o->nope2; var_dump($o);
$o = new stdClass; $o->p = str_repeat("p", 40);
$o->p2 = $o->nope3 . $o?->p; var_dump($o);
restore_error_handler();
echo "ok\n";
"#;
    check_write_lease(source, "H: Undefined property: stdClass::$cnt\nNULL\nH: Undefined array key 5\nNULL\nH: Undefined property: stdClass::$nope2\nNULL\nH: Undefined property: stdClass::$nope3\nNULL\nok\n");
}

/// The write must not land in an object allocated over the freed receiver.
#[test]
fn test_property_write_receiver_lease_write_does_not_land_in_reused_block() {
    let source = r#"<?php
set_error_handler(function ($no, $msg) { global $o, $victims; $o = null; for ($i = 0; $i < 4; $i++) { $victims[] = new stdClass; } echo "H: ", $msg, "\n"; return true; });
$victims = [];
$o = new stdClass; $o->p = str_repeat("p", 40);
$o->q .= str_repeat("t", 40);
var_dump($o);
restore_error_handler();
foreach ($victims as $i => $v) { echo $i, ":", json_encode($v), "\n"; }
"#;
    check_write_lease(source, "H: Undefined property: stdClass::$q\nNULL\n0:{}\n1:{}\n2:{}\n3:{}\n");
}

/// Arithmetic over a non-numeric string warns into the handler, so it must not skip the lease.
#[test]
fn test_property_write_receiver_lease_non_numeric_arithmetic() {
    let source = r#"<?php
set_error_handler(function ($no, $msg) { global $o; $o = null; $x = []; for ($i=0;$i<6;$i++) $x[] = str_repeat("J", 40); $GLOBALS['keep'][] = $x; echo "H: ", $msg, "\n"; return true; });
$s = $argc > 0 ? "5x" : "1";
$o = new stdClass; $o->p = str_repeat("p", 40);
$o->q = $s + 1;
var_dump($o);
restore_error_handler();
echo "ok\n";
"#;
    check_write_lease(source, "H: A non-numeric value encountered\nNULL\nok\n");
}

/// Reading a variable that may be undefined warns, so the write must keep its receiver leased.
#[test]
fn test_property_write_receiver_lease_undefined_variable_read() {
    let source = r#"<?php
set_error_handler(function ($no, $msg) { global $o; $o = null; $x = []; for ($i=0;$i<6;$i++) $x[] = str_repeat("J", 40); $GLOBALS['keep'][] = $x; echo "H: ", $msg, "\n"; return true; });
function f() {
    global $o;
    $o = new stdClass; $o->p = str_repeat("p", 40);
    if ($GLOBALS['argc'] > 5) { $v = 1; }
    $o->q = $v;
}
f();
var_dump($o);
restore_error_handler();
echo "ok\n";
"#;
    check_write_lease(source, "H: Undefined variable $v\nNULL\nok\n");
}
