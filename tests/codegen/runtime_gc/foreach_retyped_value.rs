//! Purpose:
//! Regression tests for `foreach` loops that rebind one value or key variable to a different
//! storage type than an earlier loop left in it.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime` through Rust's test harness.
//!
//! Key details:
//! - The displaced occupant must be released as the type it physically holds, so every case
//!   runs under `--heap-debug` and requires a clean leak summary.

use crate::support::compile_and_run_with_heap_debug;

/// Asserts the output and a clean heap for one program.
fn assert_clean_output(source: &str, expected: &str) {
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "stdout={} stderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, expected, "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// A later loop yields closures into a variable an earlier loop left holding a string.
#[test]
fn test_foreach_rebinds_string_value_to_closure() {
    assert_clean_output(
        r#"<?php
function z(): void {
    foreach ([["a", "b"], ["c", "d"]] as [$f, $s]) echo $f, $s;
    foreach ([fn() => 1, fn() => 2] as $f) echo $f();
}
foreach (["a", "b"] as $f) echo $f;
foreach ([fn() => 1, fn() => 2] as $f) echo $f();
z();
z();
"#,
        "ab12abcd12abcd12",
    );
}

/// Int, array and object occupants are displaced by closures, objects and arrays, for the
/// value and the key variable, inside an outer loop that repeats the whole sequence.
#[test]
fn test_foreach_rebinds_value_and_key_across_types_in_an_outer_loop() {
    assert_clean_output(
        r#"<?php
class Box { public function __construct(public int $n) {} }
function run(int $times): void {
    for ($i = 0; $i < $times; $i++) {
        foreach (["x" => "a", "y" => "b"] as $k => $v) echo $k, $v;
        foreach ([fn() => 3] as $k => $v) echo $k, $v();
        foreach ([7, 8] as $v) echo $v;
        foreach ([new Box(4), new Box(5)] as $v) echo $v->n;
        foreach ([[1, 2], [3]] as $v) echo count($v);
        foreach ([new Box(6)] as $k => $v) echo $k, $v->n;
        foreach (["p" => [9]] as $k => $v) echo $k, $v[0];
    }
}
run(2);
"#,
        "xayb0378452106p9xayb0378452106p9",
    );
}
