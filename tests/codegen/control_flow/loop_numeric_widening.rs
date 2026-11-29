//! Purpose:
//! Regression tests for loop-carried locals that change numeric kind or are boxed, and for
//! catchable zero-divisor errors of `%` with a float divisor.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - `$t = 0; for (...) { $t += 1.25; }` used to read `$t` back as the entry integer on every
//!   iteration (1.25 + 1.25 printed 2.25), and a boxed local narrowed to an integer before a loop
//!   truncated the float a later iteration stored. Expected output comes from php.
//! - `5 % (PHP_INT_MAX * 2)` folds to a float divisor that converts to `0`: the `try` around it
//!   was dropped as if the modulo could not throw.

use crate::support::*;

#[test]
fn test_loop_numeric_widening_and_float_modulo_divisors_match_php() {
    let source = r#"<?php
function a(int $r) { $i = $r; for ($k = 0; $k < 2; $k++) { echo $i, "\n"; $i = 2.5 * $r; } }
a(3);
function b(int $r) { $j = 1.5; for ($k = 0; $k < 2; $k++) { var_dump($j); $j = $r; } }
b(3);
function e(int $n) { $t = 0; for ($k = 1; $k <= $n; $k++) { $t += $k * 1.25; } echo $t, "\n"; var_dump($t); }
e(3); e(0);
$t = 0; for ($k = 1; $k <= 3; $k++) { $t += 1.25; echo $t, " "; } echo "\n";
$w = 0; $k = 1; while ($k <= 3) { $w = $w + $k / 2; $k++; } var_dump($w);
$z = 1.0; foreach ([1, 2] as $v) { $z = $z * $v; var_dump($z); $z = (int)$z; }
function g(int $r) {
    $u = ["i" => $r, "j" => 5];
    $u["i"] = $r % 7;
    for ($L0 = 0; $L0 < 2; $L0++) {
        $x = $u["i"]; var_dump($x);
        if ($r < 0) { echo "neg\n"; } else { $u = ["i" => 7 * (PHP_INT_MAX + 1000003), "j" => 2 * $r]; }
    }
    echo $u["j"], "\n";
}
g(3);
function m(int $r) {
    $i = $r;
    try { $i = 5 % (PHP_INT_MAX * 2); } catch (\DivisionByZeroError $e) { echo "DZ ", $i, "\n"; }
    try { echo 5 % 0.5, "\n"; } catch (\DivisionByZeroError $e) { echo "DZ half\n"; }
    try { echo 5 % 2.0e19, "\n"; } catch (\DivisionByZeroError $e) { echo "DZ big\n"; }
    echo "after\n";
}
m(3);
"#;
    let expected = r#"3
7.5
float(1.5)
int(3)
7.5
float(7.5)
0
int(0)
1.25 2.5 3.75 
float(3)
float(1)
int(2)
int(3)
float(6.456360425799043E+19)
6
DZ 3
DZ half
5
after
"#;
    for out in [compile_and_run_with_heap_debug(source), without_ir_opt(|| compile_and_run_with_heap_debug(source))] {
        assert!(out.success, "{}", out.stderr);
        assert_eq!(out.stdout, expected);
        assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
    }
}
