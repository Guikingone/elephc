//! Purpose:
//! Ownership of a by-value parameter whose name is bound to a reference inside the function.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime rebound_parameter_owners`.
//!
//! Key details:
//! - The binding gives the name another frame slot, so the parameter's own slot is released
//!   without ever being stored to; the frame must own the reference that release consumes.
//! - Symfony's `CurlResponse::stream()` does this to its `iterable $responses`.

use crate::support::*;

/// Runs `source` under heap-debug and requires `expected` on stdout and a clean heap.
fn assert_clean(source: &str, expected: &str) {
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "program failed: {}{}", out.stdout, out.stderr);
    assert_eq!(out.stdout, expected);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// List and `foreach` destructuring by reference leave the caller's array alone.
#[test]
fn destructuring_by_reference_over_a_parameter_keeps_the_callers_value() {
    assert_clean(
        r#"<?php
function listed(iterable $p, array $o): int { [$m, &$p] = $o; return count($p) + $m; }
function looped(iterable $p): int {
    $run = [[1, ['k' => 'v']]];
    foreach ($p as $x) {}
    foreach ($run as [$m, &$p]) { $m = count($p); }
    return $m;
}
for ($i = 0; $i < 3; $i++) {
    $kept = ["k$i", "l$i"];
    echo listed(["s$i", "t$i"], [1, [1, 2, 3]]), looped(["u$i"]), listed($kept, [1, [4]]);
    echo ' ';
    $reused = ["a$i", "b$i"];
    echo $kept[0], $kept[1], $reused[0], $reused[1], "\n";
}
"#,
        "412 k0l0a0b0\n412 k1l1a1b1\n412 k2l2a2b2\n",
    );
}

/// The same inside a generator, whose parameters live in its own frame across `yield`.
#[test]
fn a_generator_parameter_rebound_by_reference_keeps_the_callers_value() {
    assert_clean(
        r#"<?php
function stream(iterable $items): \Generator {
    $running = [];
    foreach ($items as $k => $item) { $running[7][0] = 1; $running[7][1][$k] = $item; }
    foreach ($running as [$m, &$items]) {
        foreach ($items as $k => $item) { unset($items[$k]); yield $k => $item; }
    }
}
for ($i = 0; $i < 3; $i++) {
    $kept = ["k$i", "l$i"];
    foreach (stream($kept) as $k => $v) { $other = ["x$k", "y$i"]; echo $k, $v, $other[0], ' '; }
    foreach (stream(["m$i"]) as $v) { echo $v, ' '; }
    echo $kept[0], $kept[1], "\n";
}
"#,
        "0k0x0 1l0x1 m0 k0l0\n0k1x0 1l1x1 m1 k1l1\n0k2x0 1l2x1 m2 k2l2\n",
    );
}
