//! Purpose:
//! Run-time argument errors of builtins whose wrong scalar, unknown named argument or missing
//! function php reports when the call runs rather than when the file is compiled.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output is `php -n`'s own `TypeError` / `Error` wording.

use crate::support::*;

/// Wrong scalars, unknown named arguments and undefined functions raise php's own errors.
#[test]
fn test_deferred_argument_errors_match_php() {
    let out = compile_and_run(
        r#"<?php
$cases = [
 fn() => ftp_connect([]),
 fn() => ftp_login(false, user: 'u', password: 'p'),
 fn() => readline_add_history([]),
 fn() => readline_write_history([]),
 fn() => readline(text: 'x'),
 fn() => set_include_path([]),
 fn() => get_cfg_var([]),
 fn() => ini_parse_quantity([]),
 fn() => set_include_path(path: "x"),
 fn() => assert(true, message: 'x'),
 fn() => set_time_limit(secs: 5),
 fn() => ftp_nope(),
 fn() => readline_nope(),
];
foreach ($cases as $f) {
  try { $f(); echo "no error\n"; } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
}
"#,
    );
    assert_eq!(out, "TypeError: ftp_connect(): Argument #1 ($hostname) must be of type string, array given\nError: Unknown named parameter $user\nTypeError: readline_add_history(): Argument #1 ($prompt) must be of type string, array given\nTypeError: readline_write_history(): Argument #1 ($filename) must be of type ?string, array given\nError: Unknown named parameter $text\nTypeError: set_include_path(): Argument #1 ($include_path) must be of type string, array given\nTypeError: get_cfg_var(): Argument #1 ($option) must be of type string, array given\nTypeError: ini_parse_quantity(): Argument #1 ($shorthand) must be of type string, array given\nError: Unknown named parameter $path\nError: Unknown named parameter $message\nError: Unknown named parameter $secs\nError: Call to undefined function ftp_nope()\nError: Call to undefined function readline_nope()\n");
}

/// Under `strict_types` a weak scalar for a typed parameter throws php's `TypeError`.
#[test]
fn test_deferred_strict_argument_errors_match_php() {
    let out = compile_and_run(
        r#"<?php
declare(strict_types=1);
$cases = [
 fn() => ftp_connect(21),
 fn() => ftp_connect('h', '21'),
 fn() => readline(1),
 fn() => readline_add_history(1),
 fn() => readline_callback_handler_install(1, 'strlen'),
];
foreach ($cases as $f) {
  try { $f(); echo "no error\n"; } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
}
"#,
    );
    assert_eq!(out, "TypeError: ftp_connect(): Argument #1 ($hostname) must be of type string, int given\nTypeError: ftp_connect(): Argument #2 ($port) must be of type int, string given\nTypeError: readline(): Argument #1 ($prompt) must be of type ?string, int given\nTypeError: readline_add_history(): Argument #1 ($prompt) must be of type string, int given\nTypeError: readline_callback_handler_install(): Argument #1 ($prompt) must be of type string, int given\n");
}

/// A guard dropped by a later operand, a retyped local and a null-joined local keep php's
/// run-time `TypeError` / return behavior instead of a compile-time refusal.
#[test]
fn test_narrowing_and_null_join_match_php() {
    let out = compile_and_run(
        r#"<?php
declare(strict_types=1);
function clobber(?string &$x): bool { $x = null; return true; }
function g1(?string $x): string { if ($x === null || !clobber($x)) { return ''; } return $x; }
function g2(?string $x): string { $alias = &$x; if ($x === null || !is_dir($x)) { return ''; } return $x; }
function g4(?string $x): string { if ($x === null) { return ''; } return $x; }
class Conn { public int $n = 0; }
function h(bool $flag): int { $c = null; if ($flag) { $c = new Conn(); } return $c->n; }
foreach ([fn() => g1("a"), fn() => g1(null), fn() => g2("/nonexistent-dir"), fn() => g4("k"), fn() => h(true)] as $call) {
  try { var_dump($call()); } catch (Throwable $e) { echo get_class($e), ": ", explode(", called", $e->getMessage())[0], "\n"; }
}
"#,
    );
    assert_eq!(out, "TypeError: g1(): Return value must be of type string, null returned\nstring(0) \"\"\nstring(0) \"\"\nstring(1) \"k\"\nint(0)\n");
}

/// A store through a reference to a typed static property that does not fit throws php's
/// `TypeError` when it runs.
#[test]
fn test_static_property_reference_stores_throw_like_php() {
    let out = compile_and_run(
        r#"<?php
class P { public int $p = 1; public static int $st = 2; }
function t(callable $f) { try { $f(); echo "ok\n"; } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
t(function () { $s = &P::$st; $s = null; });
t(function () { $s = &P::$st; $s = "abc"; });
echo P::$st, "\n";
"#,
    );
    assert_eq!(
        out,
        "TypeError: Cannot assign null to reference held by property P::$st of type int\n\
         TypeError: Cannot assign string to reference held by property P::$st of type int\n2\n"
    );
}

/// A call whose argument can never bind still yields the declared object type, so an arrow
/// function (or closure) returning it compiles and the callee's `TypeError` surfaces when it runs.
#[test]
fn test_definite_mismatch_in_object_returning_call_inside_a_closure() {
    let out = compile_and_run(
        r#"<?php
class Foo { public function __construct(public int $x = 1) {} }
function mk(int $x): Foo { return new Foo($x); }
$f = fn() => mk([]);
try { $f(); } catch (TypeError $e) { echo explode(", called", $e->getMessage())[0], "\n"; }
$g = function (): Foo { return mk("abc"); };
try { $g(); } catch (TypeError $e) { echo explode(", called", $e->getMessage())[0], "\n"; }
"#,
    );
    assert_eq!(
        out,
        "mk(): Argument #1 ($x) must be of type int, array given\n\
         mk(): Argument #1 ($x) must be of type int, string given\n"
    );
}

/// ftp functions check `$ftp` before their other arguments, left to right like php.
#[test]
fn test_ftp_argument_type_errors_are_checked_left_to_right() {
    let out = compile_and_run(
        r#"<?php
function t(callable $c) { try { $c(); echo "ok\n"; } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
t(fn() => ftp_chdir(false, []));
t(fn() => ftp_chmod(false, '0644', 'f'));
t(fn() => ftp_login(false, [], 1));
t(fn() => ftp_rename(1, [], []));
t(fn() => ftp_pwd(null));
"#,
    );
    assert_eq!(
        out,
        "TypeError: ftp_chdir(): Argument #1 ($ftp) must be of type FTP\\Connection, false given\n\
         TypeError: ftp_chmod(): Argument #1 ($ftp) must be of type FTP\\Connection, false given\n\
         TypeError: ftp_login(): Argument #1 ($ftp) must be of type FTP\\Connection, false given\n\
         TypeError: ftp_rename(): Argument #1 ($ftp) must be of type FTP\\Connection, int given\n\
         TypeError: ftp_pwd(): Argument #1 ($ftp) must be of type FTP\\Connection, null given\n"
    );
}

/// A float stored through a reference to a typed int property reports php's precision-loss
/// deprecation (instance and static slots alike); an integral float is silent and NaN throws.
#[test]
fn test_float_store_through_typed_reference_reports_precision_loss() {
    let out = compile_and_run(
        r#"<?php
set_error_handler(function ($n, $s) { echo "[$n] $s\n"; return true; });
class P { public int $p = 1; public static int $st = 2; }
function t(callable $f) { try { $f(); echo "ok\n"; } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
t(function () { $s = &P::$st; $s = 2.5; });
echo P::$st, "\n";
t(function () { $s = &P::$st; $s = 4.0; });
echo P::$st, "\n";
t(function () { $o = new P; $s = &$o->p; $s = -7.9; echo $o->p, "\n"; });
t(function () { $s = &P::$st; $s = NAN; });
"#,
    );
    assert_eq!(
        out,
        "[8192] Implicit conversion from float 2.5 to int loses precision\nok\n2\nok\n4\n\
         [8192] Implicit conversion from float -7.9 to int loses precision\n-7\nok\n\
         TypeError: Cannot assign float to reference held by property P::$st of type int\n"
    );
}

/// php binds a parameter in the method that runs: an override widening `array` to `mixed`
/// (instance, `static::` and interface dispatch) accepts the value its ancestor would refuse.
#[test]
fn test_mixed_argument_reaches_the_widened_override() {
    let out = compile_and_run(
        r#"<?php
class A { public function f(array $a): void { echo "A\n"; } public static function g(array $a): void { echo "gA\n"; } public static function go(mixed $v): void { static::g($v); } }
class B extends A { public function f(mixed $a): void { echo "B:", gettype($a), "\n"; } public static function g(mixed $a): void { echo "gB:", gettype($a), "\n"; } }
interface I { public function h(array $a): void; }
class C implements I { public function h(array $a): void { echo "C\n"; } }
class D implements I { public function h(mixed $a): void { echo "D:", gettype($a), "\n"; } }
function run(A $a, mixed $v): void { $a->f($v); }
function runI(I $i, mixed $v): void { $i->h($v); }
function t(callable $c) { try { $c(); } catch (Throwable $e) { echo get_class($e), ": ", explode(", called", $e->getMessage())[0], "\n"; } }
t(fn() => run(new B, 5));
t(fn() => run(new B, [1]));
t(fn() => run(new A, [1]));
t(fn() => run(new A, 5));
t(fn() => B::go(5));
t(fn() => A::go(5));
t(fn() => A::go([1]));
t(fn() => runI(new D, 5));
t(fn() => runI(new C, [1]));
t(fn() => runI(new C, 5));
"#,
    );
    assert_eq!(
        out,
        "B:integer\nB:array\nA\nTypeError: A::f(): Argument #1 ($a) must be of type array, int given\n\
         gB:integer\nTypeError: A::g(): Argument #1 ($a) must be of type array, int given\ngA\n\
         D:integer\nC\nTypeError: C::h(): Argument #1 ($a) must be of type array, int given\n"
    );
}
