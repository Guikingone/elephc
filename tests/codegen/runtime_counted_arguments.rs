//! Purpose:
//! Regression tests for call arguments whose owner or count is only known when the call runs: a
//! new object chosen by a ternary, `??` or `match`, and lists unpacked from an untyped value.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - A `?C` parameter guard borrows the boxed argument, so the caller releases it once, whether the
//!   call is made or refused: the refusal released it twice, the success never did.
//! - Expected outputs are those of php 8.5; every program must end with a clean heap.

use crate::support::*;

/// Runs `source` and requires php's output and a clean heap.
fn assert_like_php(source: &str, expected: &str) {
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "stdout: {} stderr: {}", out.stdout, out.stderr);
    assert_eq!(out.stdout, expected);
    assert!(out.stderr.contains("leak summary: clean"), "{}", out.stderr);
}

/// `f($c ? new X : null)` frees the object once, accepted or refused, in every call form.
#[test]
fn test_conditional_new_object_argument_is_released_once() {
    assert_like_php(
        r##"<?php class X { public $v = 1; } function mk(int $n): ?X { return $n ? new X : null; }
function d(?X $p): string { return $p === null ? "n" : "x"; } class K { function m(?X $p) { return d($p); } static function t(?X $p) { return d($p); } }
echo d($argc ? new X : null), d($argc > 5 ? new X : null), d(mk($argc) ?? new X), d(mk(0) ?? new X), d(match (true) { $argc > 5 => null, default => new X }), (new K)->m($argc ? new X : null), K::t($argc ? new X : null);
foreach ([1, 0] as $i) { try { echo d($i ? new K : null); } catch (TypeError $e) { echo "T"; } unset($e); }
function z(int $c) { try { return (new K)->m($c ? new K : null); } catch (TypeError $e) { return "T"; } } echo z($argc), z(0), "\n";
$e = new Exception("m", 1, $argc ? new LogicException("in") : null); echo $e->getPrevious()->getMessage();"##,
        r##"xnxxxxxTnTn
in"##,
    );
}

/// A list unpacked from a `mixed` value reports a missing argument as php does, at the
/// declaration, and a user function ignores the surplus.
#[test]
fn test_unpacked_mixed_list_argument_counts_follow_php() {
    assert_like_php(
        r##"<?php function opt($a,
  $b, $c = 3) { echo "ran|"; }
function name(
  $a,
  $b) { echo "ran|"; }
function show(Throwable $e) { echo get_class($e), ": ", str_replace(__FILE__, "F", $e->getMessage()), " @", $e->getLine(), "\n"; }
function f(mixed $v) {
  try { opt(...$v); } catch (Error $e) { show($e); }
  try { name(...$v); } catch (Error $e) { show($e); }
  try { name(...$v, b: 2); } catch (Error $e) { show($e); }
  try { name(0, ...$v); } catch (Error $e) { show($e); }
}
f([1]); f([]); f([1, 2]); f(["b" => 1]);"##,
        r##"ArgumentCountError: Too few arguments to function opt(), 1 passed in F on line 8 and at least 2 expected @2
ArgumentCountError: Too few arguments to function name(), 1 passed in F on line 9 and exactly 2 expected @5
ran|ran|ArgumentCountError: Too few arguments to function opt(), 0 passed in F on line 8 and at least 2 expected @1
ArgumentCountError: Too few arguments to function name(), 0 passed in F on line 9 and exactly 2 expected @4
ArgumentCountError: name(): Argument #1 ($a) not passed @4
ArgumentCountError: Too few arguments to function name(), 1 passed in F on line 11 and exactly 2 expected @5
ran|ran|Error: Named parameter $b overwrites previous argument @10
ran|ArgumentCountError: opt(): Argument #1 ($a) not passed @1
ArgumentCountError: name(): Argument #1 ($a) not passed @4
Error: Named parameter $b overwrites previous argument @10
ran|"##,
    );
}
