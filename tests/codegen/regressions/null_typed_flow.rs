//! Purpose:
//! Run tests for locals whose only static type is `null` but that php assigns later: a catch handler
//! the checker proves unreachable, and a by-reference capture assigned after the closure exists.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output is what `php -n` prints for the same program.
//! - Both shapes come from guzzle (`CurlFactory::discardHandle()`, `CurlMultiHandler`) and psr7
//!   (`ErrorScope`), which the closed-world build handed to the run-time autoloader instead of
//!   compiling.

use super::*;

/// `$failure !== null` behind a catch the body can never reach is dead code, not a type error.
#[test]
fn test_throw_behind_null_guard_of_an_unassigned_local_compiles() {
    let out = compile_and_run(
        r####"<?php
function run(int $a) {
    $failure = null;
    try {
        $a = $a + 1;
    } catch (\Throwable $e) {
        $failure = $e;
    }
    if ($failure !== null) {
        throw $failure;
    }
    return $a;
}
echo run(1), "\n";
"####,
    );
    assert_eq!(out, "2\n");
}

/// A `use (&$x)` capture that is `null` when the closure is created sees the value assigned later.
#[test]
fn test_by_reference_capture_assigned_after_the_closure_is_created() {
    let out = compile_and_run(
        r####"<?php
interface P { public function pending(): bool; }
class Pr implements P { public function pending(): bool { return true; } }
class State { public static function isPending(P $p): bool { return $p->pending(); } }
function wait(callable $cb) { return $cb(); }

function a() {
    $promise = null;
    $fn = function () use (&$promise) {
        if (!State::isPending($promise)) { return "settled"; }
        return "pending";
    };
    $promise = new Pr();
    return wait($fn);
}
echo a(), "\n";

function b() {
    $previous = null;
    $handler = function ($n) use (&$previous) {
        return $previous !== null && $previous($n) !== false;
    };
    $previous = fn($n) => $n > 1;
    return $handler(2) ? "yes" : "no";
}
echo b(), "\n";
"####,
    );
    assert_eq!(out, "pending\nyes\n");
}
