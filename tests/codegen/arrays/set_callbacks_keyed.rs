//! Purpose:
//! End-to-end tests for the eight key-aware callback set operations:
//! `array_diff_ukey`, `array_diff_uassoc`, `array_udiff_assoc`, `array_udiff_uassoc` and
//! their `intersect` counterparts.
//!
//! Called from:
//! - `cargo test --test codegen_tests_data set_callbacks_keyed` through Rust's test harness.
//!
//! Key details:
//! - Expected output was taken from the PHP 8.5.10 reference binary.
//! - The first array has no two keys a comparator reports as equal: php-src's result for
//!   that case depends on its internal sort.

use crate::support::*;

/// Verifies every function with closures, static and instance method callables and builtin
/// names, the empty-array cases, and PHP's `TypeError` for a non-array argument.
#[test]
fn test_keyed_callback_set_operations_match_php() {
    let out = compile_and_run(
        r#"<?php
class Cmp { static function ci($a, $b) { return strcasecmp((string) $a, (string) $b); } function num($a, $b) { return $a <=> $b; } }
$a = ["a" => "green", "b" => "brown", "c" => "blue", 0 => "red", 5 => "RED", "x" => 10, 7 => "10"];
$b = ["A" => "GREEN", "B" => "brown", 0 => "yellow", "c" => "blue", 5 => "red", "x" => "10", "7" => 10.0];
$ci = fn($x, $y) => strcasecmp((string) $x, (string) $y);
$spaceship = function ($x, $y) { return $x <=> $y; };
echo "diff_ukey ", json_encode(array_diff_ukey($a, ["A" => 1, 5 => 2], $ci)), "\n";
echo "diff_ukey ", json_encode(array_diff_ukey($a, $b, 'Cmp::ci')), "\n";
echo "intersect_ukey ", json_encode(array_intersect_ukey($a, $b, $ci)), "\n";
echo "intersect_ukey ", json_encode(array_intersect_ukey($a, $b, [new Cmp, 'num'])), "\n";
echo "diff_uassoc ", json_encode(array_diff_uassoc($a, $b, $ci)), "\n";
echo "diff_uassoc ", json_encode(array_diff_uassoc($a, $b, $spaceship)), "\n";
echo "intersect_uassoc ", json_encode(array_intersect_uassoc($a, $b, $ci)), "\n";
echo "intersect_uassoc ", json_encode(Array_Intersect_UAssoc($a, $b, ['Cmp', 'ci'])), "\n";
echo "udiff_assoc ", json_encode(array_udiff_assoc($a, $b, $ci)), "\n";
echo "udiff_assoc ", json_encode(\array_udiff_assoc($a, $b, $spaceship)), "\n";
echo "uintersect_assoc ", json_encode(array_uintersect_assoc($a, $b, $ci)), "\n";
echo "uintersect_assoc ", json_encode(array_uintersect_assoc($a, $b, 'strcasecmp')), "\n";
echo "udiff_uassoc ", json_encode(array_udiff_uassoc($a, $b, $ci, $ci)), "\n";
echo "udiff_uassoc ", json_encode(array_udiff_uassoc($a, $b, $spaceship, $ci)), "\n";
echo "uintersect_uassoc ", json_encode(array_uintersect_uassoc($a, $b, $ci, $ci)), "\n";
echo "uintersect_uassoc ", json_encode(array_uintersect_uassoc($a, $b, $ci, $spaceship)), "\n";
echo "empty ", json_encode(array_diff_ukey([], $b, $ci)), json_encode(array_intersect_ukey($a, [], $ci)), json_encode(array_udiff_assoc($a, [], $ci)), "\n";
function probe(mixed $left, mixed $right): string {
    try {
        return json_encode(array_udiff_uassoc($left, $right, 'strcmp', 'strcmp'));
    } catch (\TypeError $e) {
        return $e->getMessage();
    }
}
echo probe(["k" => "v", "z" => "w"], ["k" => "v"]), "\n", probe("x", [1]), "\n", probe([1], null), "\n";
var_dump(function_exists('array_diff_ukey'), function_exists('array_uintersect_uassoc'));
"#,
    );
    assert_eq!(
        out,
        "diff_ukey {\"b\":\"brown\",\"c\":\"blue\",\"0\":\"red\",\"x\":10,\"7\":\"10\"}\n\
         diff_ukey []\n\
         intersect_ukey {\"a\":\"green\",\"b\":\"brown\",\"c\":\"blue\",\"0\":\"red\",\"5\":\"RED\",\"x\":10,\"7\":\"10\"}\n\
         intersect_ukey {\"c\":\"blue\",\"0\":\"red\",\"5\":\"RED\",\"x\":10,\"7\":\"10\"}\n\
         diff_uassoc {\"a\":\"green\",\"0\":\"red\",\"5\":\"RED\"}\n\
         diff_uassoc {\"a\":\"green\",\"b\":\"brown\",\"0\":\"red\",\"5\":\"RED\"}\n\
         intersect_uassoc {\"b\":\"brown\",\"c\":\"blue\",\"x\":10,\"7\":\"10\"}\n\
         intersect_uassoc {\"b\":\"brown\",\"c\":\"blue\",\"x\":10,\"7\":\"10\"}\n\
         udiff_assoc {\"a\":\"green\",\"b\":\"brown\",\"0\":\"red\"}\n\
         udiff_assoc {\"a\":\"green\",\"b\":\"brown\",\"0\":\"red\",\"5\":\"RED\"}\n\
         uintersect_assoc {\"c\":\"blue\",\"5\":\"RED\",\"x\":10,\"7\":\"10\"}\n\
         uintersect_assoc {\"c\":\"blue\",\"5\":\"RED\",\"x\":10,\"7\":\"10\"}\n\
         udiff_uassoc [\"red\"]\n\
         udiff_uassoc {\"a\":\"green\",\"0\":\"red\",\"5\":\"RED\"}\n\
         uintersect_uassoc {\"a\":\"green\",\"b\":\"brown\",\"c\":\"blue\",\"5\":\"RED\",\"x\":10,\"7\":\"10\"}\n\
         uintersect_uassoc {\"c\":\"blue\",\"5\":\"RED\",\"x\":10,\"7\":\"10\"}\n\
         empty [][]{\"a\":\"green\",\"b\":\"brown\",\"c\":\"blue\",\"0\":\"red\",\"5\":\"RED\",\"x\":10,\"7\":\"10\"}\n\
         {\"z\":\"w\"}\n\
         array_udiff_uassoc(): Argument #1 ($array) must be of type array, string given\n\
         array_udiff_uassoc(): Argument #2 must be of type array, null given\n\
         bool(true)\n\
         bool(true)\n"
    );
}

/// Verifies that a rejected comparator raises PHP's `TypeError` for the right argument, the
/// value comparator before the key comparator, and that neither rejection nor a completed
/// call leaves a comparator descriptor allocated.
#[test]
fn test_keyed_callback_set_operations_release_rejected_comparators() {
    let out = compile_and_run(
        r#"<?php
function one(mixed $c): string { try { array_udiff_assoc(["a" => 1], ["a" => 2], $c); return "ok"; } catch (TypeError $e) { return $e->getMessage(); } }
function both(mixed $v, mixed $k): string { try { return json_encode(array_udiff_uassoc(["a" => 1, "b" => 2], ["a" => 2, "b" => 2], $v, $k)); } catch (TypeError $e) { return $e->getMessage(); } }
function live(): int { return memory_get_allocations() - memory_get_frees(); }
$value = fn($x, $y) => $x <=> $y; $key = fn($x, $y) => strcmp($x, $y);
echo one(5), "\n", both(5, $key), "\n", both($value, 5), "\n", both(5, 6), "\n", both($value, $key), "\n";
$a = live(); for ($i = 0; $i < 50; $i++) { one(5); }
$b = live(); for ($i = 0; $i < 50; $i++) { both(5, $key); }
$c = live(); for ($i = 0; $i < 50; $i++) { both($value, 5); }
$d = live(); for ($i = 0; $i < 50; $i++) { both($value, $key); both("strcmp", "strcmp"); }
echo $b - $a, "|", $c - $b, "|", $d - $c, "|", live() - $d, "\n";
"#,
    );
    assert_eq!(
        out,
        "array_udiff_assoc(): Argument #3 must be a valid callback, no array or string given\n\
         array_udiff_uassoc(): Argument #3 must be a valid callback, no array or string given\n\
         array_udiff_uassoc(): Argument #4 must be a valid callback, no array or string given\n\
         array_udiff_uassoc(): Argument #3 must be a valid callback, no array or string given\n\
         {\"a\":1}\n\
         0|0|0|0\n"
    );
}

/// A first-class `array_udiff_uassoc(...)` / `array_uintersect_uassoc(...)` callable keeps BOTH
/// comparators. The callable ABI truncated these two signatures to three operands (the two-array
/// form of their one-comparator siblings), dropping the key comparator: the descriptor wrapper
/// then called the backend with three args and the build failed with
/// `array_udiff_uassoc expected 4 args, got 3`.
#[test]
fn test_two_comparator_set_operations_as_first_class_callables() {
    let out = compile_and_run(
        r#"<?php
$a = ["a" => "green", "b" => "brown", "c" => "blue"];
$b = ["a" => "GREEN", "b" => "brown", "C" => "blue"];
$ci = fn($x, $y) => strcasecmp((string) $x, (string) $y);
$cmp = fn($x, $y) => $x <=> $y;
$diff = array_udiff_uassoc(...);
$intersect = array_uintersect_uassoc(...);
echo "udiff ", json_encode($diff($a, $b, $ci, $ci)), "\n";
echo "uintersect ", json_encode($intersect($a, $b, $ci, $cmp)), "\n";
"#,
    );
    // `php -n` 8.5.10 prints exactly this.
    assert_eq!(out, "udiff []\nuintersect {\"a\":\"green\",\"b\":\"brown\"}\n");
}

/// A callable string naming a comparator set operation (with a tail of further arrays) or `json_validate` works as in php.
#[test]
fn test_set_operations_and_json_validate_named_by_a_runtime_string() {
    let out = compile_and_run(
        r#"<?php
$a = ["x" => 1, "y" => 2, "z" => 3]; $b = ["x" => 1, "w" => 3]; $c = ["z" => 3, "q" => 9];
$vc = fn($p, $q) => $p <=> $q; $kc = fn($p, $q) => strcmp((string) $p, (string) $q);
$pick = $argc > 100 ? "x" : "";
foreach (["array_diff_uassoc", "array_diff_ukey", "array_intersect_uassoc", "array_intersect_ukey", "array_udiff_assoc", "array_uintersect_assoc"] as $n) {
    $f = $n . $pick; $cb = str_contains($n, "udiff") || str_contains($n, "uintersect") ? $vc : $kc;
    echo $n, " ", json_encode($f($a, $b, $cb)), json_encode($f($a, $b, $c, $cb)), json_encode(call_user_func_array($f, [$a, $b, $cb])), "\n";
}
foreach (["array_udiff_uassoc", "array_uintersect_uassoc"] as $n) {
    $f = $n . $pick;
    echo $n, " ", json_encode($f($a, $b, $vc, $kc)), json_encode($f($a, $b, $c, $vc, $kc)), json_encode(call_user_func($f, $a, $b, $vc, $kc)), "\n";
}
$g = "array_diff_ukey" . $pick;
$j = "json_validate" . $pick;
$d = $argc > 100 ? "1" : 5;
var_dump($j('[[1]]'), $j('[[1]]', $d), $j('[[1]]', 1), call_user_func_array($j, ['{"a":1}', $d, 0]));
"#,
    );
    assert_eq!(out, "array_diff_uassoc {\"y\":2,\"z\":3}{\"y\":2}{\"y\":2,\"z\":3}\narray_diff_ukey {\"y\":2,\"z\":3}{\"y\":2}{\"y\":2,\"z\":3}\narray_intersect_uassoc {\"x\":1}[]{\"x\":1}\narray_intersect_ukey {\"x\":1}[]{\"x\":1}\narray_udiff_assoc {\"y\":2,\"z\":3}{\"y\":2}{\"y\":2,\"z\":3}\narray_uintersect_assoc {\"x\":1}[]{\"x\":1}\narray_udiff_uassoc {\"y\":2,\"z\":3}{\"y\":2}{\"y\":2,\"z\":3}\narray_uintersect_uassoc {\"x\":1}[]{\"x\":1}\nbool(true)\nbool(true)\nbool(false)\nbool(true)\n");
}
