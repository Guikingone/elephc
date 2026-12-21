//! Purpose:
//! Regression tests for the `"5abc" + 7` warning on a boxed operand whose owner the user's
//! error handler drops while the arithmetic helper is still running.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - The helper pins both operand boxes across the handler and releases the pin before
//!   returning, so the casts never read a freed box and the heap ends clean.
//! - php re-reads its operand variables after the handler (its operands are the variables'
//!   own slots), so a handler that rebinds an operand changes php's result; elephc keeps the
//!   operand value the operation started with. The ordinary handler case matches `php -n`.

use crate::support::*;

/// An ordinary counting handler leaves the results and the warning count equal to `php -n`.
#[test]
fn test_numeric_string_warning_handler_keeps_results_and_count() {
    let out = compile_and_run_with_heap_debug(r#"<?php
function mk(int $i): mixed { return $i % 2 ? "5abc" . $i : 7; }
$warnings = 0;
set_error_handler(function () use (&$warnings) { $warnings++; return true; });
$a = mk(1); $b = mk(2);
var_dump($a + $b, $b + $a, $a * $a, $a - $b);
echo $warnings, "\n";
restore_error_handler();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "int(12)\nint(12)\nint(25)\nint(-2)\n5\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// A handler that drops both operand owners mid-warning neither reads freed boxes nor leaks.
#[test]
fn test_numeric_string_warning_handler_dropping_the_operands_is_memory_safe() {
    let out = compile_and_run_with_heap_debug(r#"<?php
function mk(int $i): mixed { return $i % 2 ? "5abc" . $i : 7; }
set_error_handler(function () { global $a, $b; $a = null; $b = null; return true; });
$a = mk(1); $b = mk(2);
var_dump($a + $b);
$a = mk(1); $b = mk(2);
var_dump($b + $a);
$a = mk(1); $b = mk(3);
var_dump($a * $b);
restore_error_handler();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "int(12)\nint(12)\nint(25)\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// A left operand that warned and a right operand that then throws the TypeError releases the
/// pins it took for the handler: the exceptional path leaks nothing and matches `php -n`.
#[test]
fn test_numeric_string_warning_then_type_error_releases_the_pins() {
    let out = compile_and_run_with_heap_debug(r#"<?php
function mk(int $i): mixed { return $i % 2 ? "5abc" . $i : "abc" . $i; }
$w = 0;
set_error_handler(function () use (&$w) { $w++; return true; });
$a = mk(1); $b = mk(2);
try { var_dump($a + $b); } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
try { var_dump($b + $a); } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
echo $w, "\n";
restore_error_handler();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "TypeError: Unsupported operand types: string + string\nTypeError: Unsupported operand types: string + string\n1\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
