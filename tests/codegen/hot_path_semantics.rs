//! Purpose:
//! Integration tests for hot-path lowering shortcuts: nullable-int arithmetic, frames that skip
//! the exceptional-cleanup activation, by-reference map bindings and scalar `unset` safe points.
//!
//! Called from:
//! - `cargo test --test codegen_tests_core` through Rust's test harness.
//!
//! Key details:
//! - Each fixture's expected output was produced by PHP; the heap-debug runs also require a
//!   clean leak summary so the shortcuts cannot strand an owner.

use crate::support::*;

/// A nullable-int typed-array read stays PHP arithmetic: a miss reads as 0 with its warning,
/// an overflow promotes to float and float operands keep float results.
#[test]
fn test_nullable_int_array_read_arithmetic_matches_php() {
    let out = compile_and_run_with_heap_debug(r#"<?php
// nullable-int arithmetic from typed array reads
function f(array $a, int $n): void {
  $s = 0;
  for ($i = 0; $i <= $n; $i++) { $s = ($s + $a[$i]) ^ ($s & 1); }
  echo $s, "\n";
  $t = PHP_INT_MAX;
  $t = $t + $a[0];
  var_dump($t);
  $u = 1.5 * $a[1];
  var_dump($u);
  $v = $a[2] - $a[9];
  var_dump($v);
}
f([3, 4, 5], 3);
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "10\nfloat(9.223372036854776E+18)\nfloat(6)\nint(5)\n");
    assert!(out.stderr.contains("Undefined array key 3"), "{}", out.stderr);
    assert!(out.stderr.contains("Undefined array key 9"), "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The nullable-int arithmetic matches PHP with IR optimization disabled too.
#[test]
fn test_nullable_int_array_read_arithmetic_matches_php_no_ir_opt() {
    without_ir_opt(test_nullable_int_array_read_arithmetic_matches_php);
}

/// Exceptions unwind through frames that own nothing while frames that own values still
/// release them and run their `finally`.
#[test]
fn test_exception_unwinds_through_frames_without_cleanup_activation() {
    let out = compile_and_run_with_heap_debug(r#"<?php
// exceptions through frames that own nothing
function leaf(int $n): int { if ($n === 0) throw new RuntimeException("bottom"); return leaf($n - 1) + 1; }
function mid(int $n): int { try { return leaf($n); } finally { echo "finally $n\n"; } }
function own(string $s, int $n): string { $x = str_repeat($s, 3); return $x . mid($n); }
try { echo own("ab", 3), "\n"; } catch (RuntimeException $e) { echo "caught ", $e->getMessage(), " line ", $e->getLine(), "\n"; }
function add(int $a, int $b): int { return $a + $b; }
try { echo add(PHP_INT_MAX, 1), "\n"; } catch (TypeError $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(
        out.stdout,
        "finally 3
caught bottom line 3
TypeError: add(): Return value must be of type int, float returned
"
    );
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Frames without cleanup activation unwind correctly with IR optimization disabled too.
#[test]
fn test_exception_unwinds_through_frames_without_cleanup_activation_no_ir_opt() {
    without_ir_opt(test_exception_unwinds_through_frames_without_cleanup_activation);
}

/// Runtime errors (no `throw` statement, so no backtrace readers) unwind through owner-free
/// recursive frames that publish no cleanup callback and still release the caller's string.
#[test]
fn test_runtime_error_unwinds_through_owner_free_recursion() {
    let out = compile_and_run_with_heap_debug(r#"<?php
// no `throw` statement: runtime errors unwind through owner-free frames
function pure(int $n): int { return $n < 1 ? intdiv(1, $n) : pure($n - 1) + 1; }
function wrap(int $n): string { $tag = str_repeat("w", $n); try { return $tag . pure($n); } finally { echo "release $tag\n"; } }
for ($i = 2; $i < 4; $i++) {
  try { echo wrap($i), "\n"; } catch (DivisionByZeroError $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
}
echo pure(-1) === 0 ? "zero" : "nonzero", "\n";
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(
        out.stdout,
        "release ww
DivisionByZeroError: Division by zero
release www
DivisionByZeroError: Division by zero
nonzero
"
    );
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The owner-free recursion unwinds correctly with IR optimization disabled too.
#[test]
fn test_runtime_error_unwinds_through_owner_free_recursion_no_ir_opt() {
    without_ir_opt(test_runtime_error_unwinds_through_owner_free_recursion);
}

/// A recursive integer function in a module that never builds a backtrace publishes no frame
/// activation at all: it owns nothing the unwinder would have to release.
#[test]
fn test_owner_free_recursion_skips_the_frame_activation() {
    let (out, asm) = compile_and_run_with_heap_debug_and_asm(r#"<?php
function fib(int $n): int { return $n < 2 ? $n : fib($n - 1) + fib($n - 2); }
echo fib(15 + $argc), "\n";
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "987
");
    let fib = asm
        .split("# @fn name=fib ")
        .nth(1)
        .and_then(|rest| rest.split("# @endfn name=fib").next())
        .expect("fib body");
    assert!(!fib.contains("_exc_call_frame_top"), "an owner-free frame skips the activation:
{fib}");
}

/// Repeated `&$map[$k]` bindings on an already-Mixed map, entries added after the first
/// widening, copy-on-write splits and scalar or cyclic `unset` targets all match PHP.
#[test]
fn test_repeated_map_reference_bindings_and_unset_safe_points() {
    let (out, asm) = compile_and_run_with_heap_debug_and_asm(r#"<?php
// references into a map whose header is already Mixed, plus unset gating
$m = [];
for ($i = 0; $i < 5; $i++) { $m["k$i"] = $i; }
for ($r = 0; $r < 3; $r++) {
  foreach (["k0", "k3", "k9"] as $k) { $ref = &$m[$k]; $ref = $ref + 1; unset($ref); }
  $m["n$r"] = $r * 10;
  $ref2 = &$m["n$r"]; $ref2 .= "!"; unset($ref2);
}
$copy = $m; $q = &$m["k0"]; $q = 100; unset($q);
var_dump($m, $copy["k0"]);
// unset of a local holding an array cycle must still allow collection
class N { public $o; }
for ($i = 0; $i < 3; $i++) { $a = new N; $a->o = $a; $x = [$a]; $x[1] = $x; unset($a); unset($x); }
echo gc_collect_cycles() >= 0 ? "ok\n" : "bad\n";
$s = "str"; unset($s); $n = 5; unset($n); $f = 1.5; unset($f);
var_dump(isset($s), isset($n), isset($f));
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, r#"array(9) {
  ["k0"]=>
  int(100)
  ["k1"]=>
  int(1)
  ["k2"]=>
  int(2)
  ["k3"]=>
  int(6)
  ["k4"]=>
  int(4)
  ["k9"]=>
  int(3)
  ["n0"]=>
  string(2) "0!"
  ["n1"]=>
  string(3) "10!"
  ["n2"]=>
  string(3) "20!"
}
int(3)
ok
bool(false)
bool(false)
bool(false)
"#);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
    assert!(asm.contains("__rt_hash_to_mixed_once"), "map reference bindings skip re-widening");
}

/// The map-reference and unset shortcuts match PHP with IR optimization disabled too.
#[test]
fn test_repeated_map_reference_bindings_and_unset_safe_points_no_ir_opt() {
    without_ir_opt(|| {
        let out = compile_and_run_with_heap_debug(r#"<?php
// references into a map whose header is already Mixed, plus unset gating
$m = [];
for ($i = 0; $i < 5; $i++) { $m["k$i"] = $i; }
for ($r = 0; $r < 3; $r++) {
  foreach (["k0", "k3", "k9"] as $k) { $ref = &$m[$k]; $ref = $ref + 1; unset($ref); }
  $m["n$r"] = $r * 10;
  $ref2 = &$m["n$r"]; $ref2 .= "!"; unset($ref2);
}
$copy = $m; $q = &$m["k0"]; $q = 100; unset($q);
var_dump($m, $copy["k0"]);
// unset of a local holding an array cycle must still allow collection
class N { public $o; }
for ($i = 0; $i < 3; $i++) { $a = new N; $a->o = $a; $x = [$a]; $x[1] = $x; unset($a); unset($x); }
echo gc_collect_cycles() >= 0 ? "ok\n" : "bad\n";
$s = "str"; unset($s); $n = 5; unset($n); $f = 1.5; unset($f);
var_dump(isset($s), isset($n), isset($f));
"#);
        assert!(out.success, "{}", out.stderr);
        assert_eq!(out.stdout, r#"array(9) {
  ["k0"]=>
  int(100)
  ["k1"]=>
  int(1)
  ["k2"]=>
  int(2)
  ["k3"]=>
  int(6)
  ["k4"]=>
  int(4)
  ["k9"]=>
  int(3)
  ["n0"]=>
  string(2) "0!"
  ["n1"]=>
  string(3) "10!"
  ["n2"]=>
  string(3) "20!"
}
int(3)
ok
bool(false)
bool(false)
bool(false)
"#);
        assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
    });
}

/// `unset()` of a maybe-undefined local keeps its value's lifetime exact: the defined path runs
/// the destructor at the unset and neither path leaves a boxed copy behind.
#[test]
fn test_unset_of_maybe_undefined_locals_releases_exactly() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class N { public $name; function __construct($n) { $this->name = $n; } function __destruct() { echo "D:", $this->name, "\n"; } }
function t(bool $c, string $n, bool $say) { if ($c) { $m = new N($n); } $i = 1; unset($m); unset($i); if ($say) echo "after $n\n"; }
function s(bool $c) { if ($c) { $m = 5; } unset($m); }
t(true, "a", true); t(false, "b", true);
for ($k = 0; $k < 1000; $k++) { t(false, "x", false); s($k % 2 === 0); }
echo "end\n";
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "D:a\nafter a\nafter b\nend\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Scalar and reference `unset()` safe points still bound garbage cycles stranded elsewhere, so
/// a loop that strands a cycle per call runs in the fixed heap as it does in PHP.
#[test]
fn test_scalar_unset_safe_points_bound_stranded_cycles() {
    let out = compile_and_run(r#"<?php
class N { public $o; public $pad; }
function cyc() { $a = new N; $b = new N; $a->o = $b; $b->o = $a; $a->pad = str_repeat("x", 200); return $a; }
function w(int $i): int { $map = ["a" => 1, "b" => 2]; cyc(); $r = &$map["a"]; $r += $i; unset($r); return $map["a"]; }
function v(int $i): int { cyc(); $t = $i * 2; $r = $t; unset($t); return $r; }
$s = 0; for ($i = 0; $i < 600000; $i++) { $s += w($i); } echo $s, "\n";
$s = 0; for ($i = 0; $i < 600000; $i++) { $s += v($i); } echo $s, "\n";
"#);
    assert_eq!(out, "180000300000\n359999400000\n");
}

/// `$object->$name(...)` on a known receiver class dispatches directly for public methods,
/// matching PHP's case-insensitive lookup, defaults, overrides, exceptions and errors.
#[test]
fn test_dynamic_method_name_calls_on_known_receivers() {
    let out = compile_and_run_with_heap_debug(r#"<?php
abstract class Shape { public int $w = 0; abstract public function area(int $k): int; public static function make(int $k): int { return $k + 1; } }
final class Sq extends Shape { public int $w = 3; public function area(int $k): int { return $this->w * $k; } }
final class Re extends Shape { public int $w = 2; public function area(int $k): int { return $this->w + $k; } }
class Base { public function hi(string $s = "x"): string { return "base:$s"; } private function sec(): string { return "secret"; } public function call(string $m) { return $this->$m(); } }
class Kid extends Base { public function hi(string $s = "y"): string { return "kid:$s"; } public function extra(): int { return 42; } }
class Thrower { public function boom(int $x): int { if ($x > 1) throw new RuntimeException("boom $x"); return $x; } }
function opaque(string $s): string { return $s; }
$sq = new Sq(); $m = opaque('AREA'); $mk = opaque('Make');
$s = 0; for ($i = 0; $i < 5; $i++) { $s += $sq->$mk($i); $s += $sq->$m($i); }
echo $s, "\n";
$poly = [new Sq(), new Re()];
foreach ($poly as $p) { echo $p->$m(4), " "; echo "\n"; }
$b = new Base(); $k = new Kid(); $h = opaque('hi');
echo $b->$h(), " ", $b->$h("q"), " ", $k->$h(), "\n";
$e = opaque('extra'); $kb = $k; echo $kb->$e(), "\n";
echo $b->call('sec'), "\n";
try { echo $sq->$m(); } catch (ArgumentCountError $ex) { echo "ACE\n"; }
$t = new Thrower(); $bm = opaque('boom');
try { echo $t->$bm(1), "\n"; echo $t->$bm(2), "\n"; } catch (RuntimeException $ex) { echo $ex->getMessage(), "\n"; }
$arr = [5, 6]; echo $sq->$m($arr[1] + 1), "\n";
var_dump($sq->$m(2), $k->$h("z"));
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(
        out.stdout,
        "45\n12 \n6 \nbase:x base:q kid:y\n42\nsecret\nACE\n1\nboom 2\n21\nint(6)\nstring(5) \"kid:z\"\n"
    );
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The direct dynamic-method dispatch matches PHP with IR optimization disabled too.
#[test]
fn test_dynamic_method_name_calls_on_known_receivers_no_ir_opt() {
    without_ir_opt(test_dynamic_method_name_calls_on_known_receivers);
}

/// Arguments that PHP must coerce or reject keep the generic dynamic-call path, so the direct
/// dispatch never passes an unconverted value or skips a `TypeError`.
#[test]
fn test_dynamic_method_name_calls_keep_argument_coercion() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class T { public function i(int $x): int { return $x + 1; } public function f(float $x): float { return $x * 2; } public function s(string $x): string { return $x . "!"; } public function b(bool $x): string { return $x ? "y" : "n"; } public function n(?int $x): string { return var_export($x, true); } }
function opaque(string $s): string { return $s; }
$t = new T(); $i = opaque('i'); $f = opaque('f'); $sn = opaque('s'); $b = opaque('b'); $n = opaque('n');
$str = opaque("41"); $flt = 41.0; $num = 3; $nul = null; $arr = [1]; $mix = json_decode('"abc"');
var_dump($t->$i($str), $t->$i($flt), $t->$f(opaque("1.5")), $t->$f($num), $t->$sn($num), $t->$b(opaque("x")), $t->$n(2.0));
foreach ([$nul, $arr, $mix] as $bad) { try { var_dump($t->$i($bad)); } catch (TypeError $e) { echo "TypeError\n"; } }
try { $t->$sn($arr); } catch (TypeError $e) { echo "TypeError\n"; }
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(
        out.stdout,
        "int(42)\nint(42)\nfloat(3)\nfloat(6)\nstring(2) \"3!\"\nstring(1) \"y\"\nstring(1) \"2\"\nTypeError\nTypeError\nTypeError\nTypeError\n"
    );
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
