//! Purpose:
//! Ownership regressions for builtin results merged out of a call split on a null argument.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime` through Rust's test harness.
//!
//! Key details:
//! - The fixture is a table: builtins with a nullable or optional scalar, each result returned,
//!   assigned, echoed, concatenated, stored and discarded, with the argument spelled as a
//!   literal, an int, a null and a `?int` variable. The expected output is `php -n`'s.

use crate::support::*;

/// Every consumer of a merged builtin result owns it exactly once.
#[test]
fn test_builtin_results_through_null_splits_are_released_once() {
    let out = compile_and_run_with_heap_debug(include_str!("fixtures/builtin_null_split_results.php"));
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, include_str!("fixtures/builtin_null_split_results.out"));
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// A function returning `substr()` with a computed length drops the merged copy it persists.
#[test]
fn test_returned_substr_with_computed_length_does_not_leak() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
function f(string $m, int $a): string { return substr($m, 0, 2 - $a); }
$m = $argc > 0 ? "aa:bb:cc" : "x";
for ($i = 0; $i < 3; $i++) { $k = f($m, 0); echo $k; }
"#,
    );
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "aaaaaa");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
