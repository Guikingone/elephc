//! Purpose:
//! Regression tests for closures copied from one array to another by a runtime array helper.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Each closure captures the loop counter, so it is a counted runtime descriptor. The copy has to
//!   take its own share: without it, the source array frees the closure the result still holds.
//! - `spare` allocates between the copy and the calls, so a freed descriptor is overwritten.

use crate::support::*;

/// Runs `body` three times with helpers that build closure arrays, and requires `expected` on
/// stdout with a clean heap.
fn assert_copied_closures(body: &str, expected: &str) {
    let source = format!(
        r#"<?php
function named(int $i): array {{ return ["a" => fn(int $v) => $v + $i, "b" => fn(int $v) => $v * $i]; }}
function listed(int $i): array {{ return [fn(int $v) => $v + $i, fn(int $v) => $v * $i]; }}
function show(array $r): void {{
    $spare = [str_repeat("x", 40), str_repeat("y", 48)];
    foreach ($r as $k => $c) {{ echo $k, "=", $c(3), " "; }}
}}
for ($i = 1; $i < 4; $i++) {{ {body} }}
"#
    );
    let out = compile_and_run_with_heap_debug(&source);
    assert!(out.success, "stdout: {} stderr: {}", out.stdout, out.stderr);
    assert_eq!(out.stdout, expected);
    assert!(out.stderr.contains("leak summary: clean"), "{}", out.stderr);
}

/// The union operator keeps the closures it takes from its right operand, for each storage pair.
#[test]
fn test_array_union_retains_copied_closures() {
    assert_copied_closures(
        r#"show(named($i) + ["c" => fn(int $v) => $v - $i]);"#,
        "a=4 b=3 c=2 a=5 b=6 c=1 a=6 b=9 c=0 ",
    );
    assert_copied_closures(
        r#"show(named($i) + listed($i));"#,
        "a=4 b=3 0=4 1=3 a=5 b=6 0=5 1=6 a=6 b=9 0=6 1=9 ",
    );
    assert_copied_closures(
        r#"show([fn(int $v) => $v - $i] + listed($i));"#,
        "0=2 1=3 0=1 1=6 0=0 1=9 ",
    );
}

/// The copying array functions keep the closures they place in their result.
#[test]
fn test_array_copy_functions_retain_copied_closures() {
    assert_copied_closures(
        r#"show(array_reverse(named($i))); show(array_reverse(listed($i), true));"#,
        "b=3 a=4 1=3 0=4 b=6 a=5 1=6 0=5 b=9 a=6 1=9 0=6 ",
    );
    assert_copied_closures(
        r#"show(array_replace(named($i), ["a" => fn(int $v) => $v - $i]));"#,
        "a=2 b=3 a=1 b=6 a=0 b=9 ",
    );
    assert_copied_closures(
        r#"show(array_merge_recursive(named($i), ["c" => fn(int $v) => $v - $i]));"#,
        "a=4 b=3 c=2 a=5 b=6 c=1 a=6 b=9 c=0 ",
    );
    assert_copied_closures(
        r#"show(array_slice(listed($i), 1, 1, true)); show(array_values(named($i)));"#,
        "1=3 0=4 1=3 1=6 0=5 1=6 1=9 0=6 1=9 ",
    );
}

/// The functions that repeat or extract one value keep each closure they store.
#[test]
fn test_array_fill_and_column_retain_copied_closures() {
    assert_copied_closures(
        r#"show(array_fill(0, 2, fn(int $v) => $v - $i)); show(array_fill(5, 2, fn(int $v) => $v - $i));"#,
        "0=2 1=2 5=2 6=2 0=1 1=1 5=1 6=1 0=0 1=0 5=0 6=0 ",
    );
    assert_copied_closures(
        r#"show(array_fill_keys(["m", "n"], fn(int $v) => $v - $i));"#,
        "m=2 n=2 m=1 n=1 m=0 n=0 ",
    );
    assert_copied_closures(
        r#"show(array_column([["f" => fn(int $v) => $v - $i]], "f"));"#,
        "0=2 0=1 0=0 ",
    );
}
