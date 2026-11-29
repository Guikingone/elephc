//! Purpose:
//! Regression tests for integer arithmetic written into an element of an inferred `array<int>`:
//! an overflowing `+`, `-`, `*` or `**` yields a PHP float, which the element must keep.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - The lowering used to cast the boxed "int or float" result back to an integer for the typed
//!   slot, so `$r[0] = PHP_INT_MAX + 1` stored `PHP_INT_MIN`. Expected output comes from php.

use crate::support::*;

/// Plain, compound, nested, hash, property and static-property element writes of overflowing
/// integer arithmetic keep PHP's float result, with and without the EIR optimizer.
#[test]
fn test_overflowing_int_arithmetic_element_writes_keep_the_float() {
    let source = r#"<?php
function k(int $a, int $b) { $r = [0]; $r[0] = $a + $b; return $r[0]; }
var_dump(k(PHP_INT_MAX, 2));
function h(int $a, int $b) { $r = [0]; $r[0] = $r[0] + $a * $b; return $r[0]; }
var_dump(h(PHP_INT_MAX, 2));
function kk(int $a, int $b) { $r = [0]; $r[0] += $a + $b; return $r[0]; }
var_dump(kk(PHP_INT_MAX, 2));
function m(int $a) { $r = [PHP_INT_MAX]; $r[0] += $a; return $r[0]; }
var_dump(m(1));
function f(int $a, int $b) { $r = [0]; $r[0] += $a * $b; return $r; }
var_dump(f(PHP_INT_MAX, 2));
var_dump(f(3, 2));
function loopy(int $n) { $r = [1, 1]; for ($i = 0; $i < $n; $i++) { $r[1] = $r[1] * 3; } return $r; }
var_dump(loopy(45));
function hh(int $a) { $h = ['a' => 1]; $h['a'] = $h['a'] + $a; return $h; }
var_dump(hh(PHP_INT_MAX));
function nest(int $a) { $g = [[1]]; $g[0][0] = $g[0][0] + $a; return $g; }
var_dump(nest(PHP_INT_MAX));
function pw(int $a) { $r = [0]; $r[0] = $a ** 30; return $r; }
var_dump(pw(10));
class P { public array $p = [0]; public static array $s = [0]; }
$o = new P; $big = PHP_INT_MAX; $o->p[0] = $big + 1; var_dump($o->p);
P::$s[0] = $big * 2; var_dump(P::$s);
$t = [5]; $t[0] = $big - (-$big); var_dump($t);
"#;
    let expected = r#"float(9.223372036854776E+18)
float(1.8446744073709552E+19)
float(9.223372036854776E+18)
float(9.223372036854776E+18)
array(1) {
  [0]=>
  float(1.8446744073709552E+19)
}
array(1) {
  [0]=>
  int(6)
}
array(2) {
  [0]=>
  int(1)
  [1]=>
  float(2.954312706550834E+21)
}
array(1) {
  ["a"]=>
  float(9.223372036854776E+18)
}
array(1) {
  [0]=>
  array(1) {
    [0]=>
    float(9.223372036854776E+18)
  }
}
array(1) {
  [0]=>
  float(1.0E+30)
}
array(1) {
  [0]=>
  float(9.223372036854776E+18)
}
array(1) {
  [0]=>
  float(1.8446744073709552E+19)
}
array(1) {
  [0]=>
  float(1.8446744073709552E+19)
}
"#;
    for out in [compile_and_run_with_heap_debug(source), without_ir_opt(|| compile_and_run_with_heap_debug(source))] {
        assert!(out.success, "{}", out.stderr);
        assert_eq!(out.stdout, expected);
        assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
    }
}
