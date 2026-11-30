//! Purpose:
//! Regression tests for boxed (`mixed`) arguments bound to declared scalar parameters.
//!
//! Key details:
//! - A `mixed` value reaching a declared `int`/`float`/`bool`/`string` parameter used to be
//!   unboxed blindly (`"x"`, `null` and arrays became garbage integers). It now follows PHP's
//!   weak coercion rules, or strict acceptance under `strict_types`, and throws the same
//!   `TypeError` after every argument was evaluated, for functions, methods, constructors,
//!   spread and named arguments. Expected output comes from php; the `called in` path is the
//!   test's temporary source file, so it is normalized before comparison.

use crate::support::*;

fn normalize(stdout: &str) -> String {
    stdout.lines().map(|line| match (line.find(", called in "), line.rfind(" on line ")) {
        (Some(start), Some(end)) if end > start => format!("{}, called in FILE{}", &line[..start], &line[end..]),
        _ => line.to_string(),
    }).collect::<Vec<_>>().join("\n") + "\n"
}

fn check(source: &str, expected: &str) {
    let output = compile_and_run_with_heap_debug(source);
    assert!(output.success, "stdout={} stderr={}", output.stdout, output.stderr);
    assert_eq!(normalize(&output.stdout), normalize(expected));
    assert!(output.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", output.stderr);
}

#[test]
fn test_mixed_arguments_follow_weak_scalar_parameter_binding() {
    check(r#"<?php
class A { function m(int $x) { return $x * 2; } static function s(float $x) { return $x / 2; } function __construct(public int $p = 0) {} }
function f(int $x, string $y = "d") { return "$x/$y"; }
function b(bool $v) { return $v ? "T" : "F"; }
function vals() { return ["5", 2.0, "x", null, [1], " 3", true, "1e3", 1.0E20, new stdClass]; }
foreach (vals() as $v) {
  try { echo f($v), "\n"; } catch (TypeError $e) { echo "F ", $e->getMessage(), "\n"; }
  try { echo f(1, $v), "\n"; } catch (TypeError $e) { echo "F2 ", $e->getMessage(), "\n"; }
  try { echo (new A)->m($v), "\n"; } catch (TypeError $e) { echo "M ", $e->getMessage(), "\n"; }
  try { echo A::s($v), "\n"; } catch (TypeError $e) { echo "S ", $e->getMessage(), "\n"; }
  try { echo (new A($v))->p, "\n"; } catch (TypeError $e) { echo "C ", $e->getMessage(), "\n"; }
  try { echo b($v), "\n"; } catch (TypeError $e) { echo "B ", $e->getMessage(), "\n"; }
  try { echo f(...[$v]), "\n"; } catch (TypeError $e) { echo "SP ", $e->getMessage(), "\n"; }
  try { echo f(y: $v, x: 4), "\n"; } catch (TypeError $e) { echo "N ", $e->getMessage(), "\n"; }
}
function order(mixed $a, mixed $b) {
  try { f($a, (function () { echo "second\n"; return "y"; })()); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
}
order(null, 1);
"#, r#"5/d
1/5
10
2.5
5
T
5/d
4/5
2/d
1/2
4
1
2
T
2/d
4/2
F f(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/w.php on line 7
1/x
M A::m(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/w.php on line 9
S A::s(): Argument #1 ($x) must be of type float, string given, called in /tmp/t7/tt/w.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, string given, called in /tmp/t7/tt/w.php on line 11
T
SP f(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/w.php on line 13
4/x
F f(): Argument #1 ($x) must be of type int, null given, called in /tmp/t7/tt/w.php on line 7
F2 f(): Argument #2 ($y) must be of type string, null given, called in /tmp/t7/tt/w.php on line 8
M A::m(): Argument #1 ($x) must be of type int, null given, called in /tmp/t7/tt/w.php on line 9
S A::s(): Argument #1 ($x) must be of type float, null given, called in /tmp/t7/tt/w.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, null given, called in /tmp/t7/tt/w.php on line 11
B b(): Argument #1 ($v) must be of type bool, null given, called in /tmp/t7/tt/w.php on line 12
SP f(): Argument #1 ($x) must be of type int, null given, called in /tmp/t7/tt/w.php on line 13
N f(): Argument #2 ($y) must be of type string, null given, called in /tmp/t7/tt/w.php on line 14
F f(): Argument #1 ($x) must be of type int, array given, called in /tmp/t7/tt/w.php on line 7
F2 f(): Argument #2 ($y) must be of type string, array given, called in /tmp/t7/tt/w.php on line 8
M A::m(): Argument #1 ($x) must be of type int, array given, called in /tmp/t7/tt/w.php on line 9
S A::s(): Argument #1 ($x) must be of type float, array given, called in /tmp/t7/tt/w.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, array given, called in /tmp/t7/tt/w.php on line 11
B b(): Argument #1 ($v) must be of type bool, array given, called in /tmp/t7/tt/w.php on line 12
SP f(): Argument #1 ($x) must be of type int, array given, called in /tmp/t7/tt/w.php on line 13
N f(): Argument #2 ($y) must be of type string, array given, called in /tmp/t7/tt/w.php on line 14
3/d
1/ 3
6
1.5
3
T
3/d
4/ 3
1/d
1/1
2
0.5
1
T
1/d
4/1
1000/d
1/1e3
2000
500
1000
T
1000/d
4/1e3
F f(): Argument #1 ($x) must be of type int, float given, called in /tmp/t7/tt/w.php on line 7
1/1.0E+20
M A::m(): Argument #1 ($x) must be of type int, float given, called in /tmp/t7/tt/w.php on line 9
5.0E+19
C A::__construct(): Argument #1 ($p) must be of type int, float given, called in /tmp/t7/tt/w.php on line 11
T
SP f(): Argument #1 ($x) must be of type int, float given, called in /tmp/t7/tt/w.php on line 13
4/1.0E+20
F f(): Argument #1 ($x) must be of type int, stdClass given, called in /tmp/t7/tt/w.php on line 7
F2 f(): Argument #2 ($y) must be of type string, stdClass given, called in /tmp/t7/tt/w.php on line 8
M A::m(): Argument #1 ($x) must be of type int, stdClass given, called in /tmp/t7/tt/w.php on line 9
S A::s(): Argument #1 ($x) must be of type float, stdClass given, called in /tmp/t7/tt/w.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, stdClass given, called in /tmp/t7/tt/w.php on line 11
B b(): Argument #1 ($v) must be of type bool, stdClass given, called in /tmp/t7/tt/w.php on line 12
SP f(): Argument #1 ($x) must be of type int, stdClass given, called in /tmp/t7/tt/w.php on line 13
N f(): Argument #2 ($y) must be of type string, stdClass given, called in /tmp/t7/tt/w.php on line 14
second
f(): Argument #1 ($x) must be of type int, null given, called in /tmp/t7/tt/w.php on line 17
"#);
}

#[test]
fn test_mixed_arguments_follow_strict_scalar_parameter_binding() {
    check(r#"<?php declare(strict_types=1);
class A { function m(int $x) { return $x * 2; } static function s(float $x) { return $x / 2; } function __construct(public int $p = 0) {} }
function f(int $x, string $y = "d") { return "$x/$y"; }
function b(bool $v) { return $v ? "T" : "F"; }
function vals() { return ["5", 2.0, "x", null, [1], " 3", true, "1e3", 1.0E20, new stdClass]; }
foreach (vals() as $v) {
  try { echo f($v), "\n"; } catch (TypeError $e) { echo "F ", $e->getMessage(), "\n"; }
  try { echo f(1, $v), "\n"; } catch (TypeError $e) { echo "F2 ", $e->getMessage(), "\n"; }
  try { echo (new A)->m($v), "\n"; } catch (TypeError $e) { echo "M ", $e->getMessage(), "\n"; }
  try { echo A::s($v), "\n"; } catch (TypeError $e) { echo "S ", $e->getMessage(), "\n"; }
  try { echo (new A($v))->p, "\n"; } catch (TypeError $e) { echo "C ", $e->getMessage(), "\n"; }
  try { echo b($v), "\n"; } catch (TypeError $e) { echo "B ", $e->getMessage(), "\n"; }
  try { echo f(...[$v]), "\n"; } catch (TypeError $e) { echo "SP ", $e->getMessage(), "\n"; }
  try { echo f(y: $v, x: 4), "\n"; } catch (TypeError $e) { echo "N ", $e->getMessage(), "\n"; }
}
function order(mixed $a, mixed $b) {
  try { f($a, (function () { echo "second\n"; return "y"; })()); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
}
order(null, 1);
"#, r#"F f(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 7
1/5
M A::m(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 9
S A::s(): Argument #1 ($x) must be of type float, string given, called in /tmp/t7/tt/s.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, string given, called in /tmp/t7/tt/s.php on line 11
B b(): Argument #1 ($v) must be of type bool, string given, called in /tmp/t7/tt/s.php on line 12
SP f(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 13
4/5
F f(): Argument #1 ($x) must be of type int, float given, called in /tmp/t7/tt/s.php on line 7
F2 f(): Argument #2 ($y) must be of type string, float given, called in /tmp/t7/tt/s.php on line 8
M A::m(): Argument #1 ($x) must be of type int, float given, called in /tmp/t7/tt/s.php on line 9
1
C A::__construct(): Argument #1 ($p) must be of type int, float given, called in /tmp/t7/tt/s.php on line 11
B b(): Argument #1 ($v) must be of type bool, float given, called in /tmp/t7/tt/s.php on line 12
SP f(): Argument #1 ($x) must be of type int, float given, called in /tmp/t7/tt/s.php on line 13
N f(): Argument #2 ($y) must be of type string, float given, called in /tmp/t7/tt/s.php on line 14
F f(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 7
1/x
M A::m(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 9
S A::s(): Argument #1 ($x) must be of type float, string given, called in /tmp/t7/tt/s.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, string given, called in /tmp/t7/tt/s.php on line 11
B b(): Argument #1 ($v) must be of type bool, string given, called in /tmp/t7/tt/s.php on line 12
SP f(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 13
4/x
F f(): Argument #1 ($x) must be of type int, null given, called in /tmp/t7/tt/s.php on line 7
F2 f(): Argument #2 ($y) must be of type string, null given, called in /tmp/t7/tt/s.php on line 8
M A::m(): Argument #1 ($x) must be of type int, null given, called in /tmp/t7/tt/s.php on line 9
S A::s(): Argument #1 ($x) must be of type float, null given, called in /tmp/t7/tt/s.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, null given, called in /tmp/t7/tt/s.php on line 11
B b(): Argument #1 ($v) must be of type bool, null given, called in /tmp/t7/tt/s.php on line 12
SP f(): Argument #1 ($x) must be of type int, null given, called in /tmp/t7/tt/s.php on line 13
N f(): Argument #2 ($y) must be of type string, null given, called in /tmp/t7/tt/s.php on line 14
F f(): Argument #1 ($x) must be of type int, array given, called in /tmp/t7/tt/s.php on line 7
F2 f(): Argument #2 ($y) must be of type string, array given, called in /tmp/t7/tt/s.php on line 8
M A::m(): Argument #1 ($x) must be of type int, array given, called in /tmp/t7/tt/s.php on line 9
S A::s(): Argument #1 ($x) must be of type float, array given, called in /tmp/t7/tt/s.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, array given, called in /tmp/t7/tt/s.php on line 11
B b(): Argument #1 ($v) must be of type bool, array given, called in /tmp/t7/tt/s.php on line 12
SP f(): Argument #1 ($x) must be of type int, array given, called in /tmp/t7/tt/s.php on line 13
N f(): Argument #2 ($y) must be of type string, array given, called in /tmp/t7/tt/s.php on line 14
F f(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 7
1/ 3
M A::m(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 9
S A::s(): Argument #1 ($x) must be of type float, string given, called in /tmp/t7/tt/s.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, string given, called in /tmp/t7/tt/s.php on line 11
B b(): Argument #1 ($v) must be of type bool, string given, called in /tmp/t7/tt/s.php on line 12
SP f(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 13
4/ 3
F f(): Argument #1 ($x) must be of type int, true given, called in /tmp/t7/tt/s.php on line 7
F2 f(): Argument #2 ($y) must be of type string, true given, called in /tmp/t7/tt/s.php on line 8
M A::m(): Argument #1 ($x) must be of type int, true given, called in /tmp/t7/tt/s.php on line 9
S A::s(): Argument #1 ($x) must be of type float, true given, called in /tmp/t7/tt/s.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, true given, called in /tmp/t7/tt/s.php on line 11
T
SP f(): Argument #1 ($x) must be of type int, true given, called in /tmp/t7/tt/s.php on line 13
N f(): Argument #2 ($y) must be of type string, true given, called in /tmp/t7/tt/s.php on line 14
F f(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 7
1/1e3
M A::m(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 9
S A::s(): Argument #1 ($x) must be of type float, string given, called in /tmp/t7/tt/s.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, string given, called in /tmp/t7/tt/s.php on line 11
B b(): Argument #1 ($v) must be of type bool, string given, called in /tmp/t7/tt/s.php on line 12
SP f(): Argument #1 ($x) must be of type int, string given, called in /tmp/t7/tt/s.php on line 13
4/1e3
F f(): Argument #1 ($x) must be of type int, float given, called in /tmp/t7/tt/s.php on line 7
F2 f(): Argument #2 ($y) must be of type string, float given, called in /tmp/t7/tt/s.php on line 8
M A::m(): Argument #1 ($x) must be of type int, float given, called in /tmp/t7/tt/s.php on line 9
5.0E+19
C A::__construct(): Argument #1 ($p) must be of type int, float given, called in /tmp/t7/tt/s.php on line 11
B b(): Argument #1 ($v) must be of type bool, float given, called in /tmp/t7/tt/s.php on line 12
SP f(): Argument #1 ($x) must be of type int, float given, called in /tmp/t7/tt/s.php on line 13
N f(): Argument #2 ($y) must be of type string, float given, called in /tmp/t7/tt/s.php on line 14
F f(): Argument #1 ($x) must be of type int, stdClass given, called in /tmp/t7/tt/s.php on line 7
F2 f(): Argument #2 ($y) must be of type string, stdClass given, called in /tmp/t7/tt/s.php on line 8
M A::m(): Argument #1 ($x) must be of type int, stdClass given, called in /tmp/t7/tt/s.php on line 9
S A::s(): Argument #1 ($x) must be of type float, stdClass given, called in /tmp/t7/tt/s.php on line 10
C A::__construct(): Argument #1 ($p) must be of type int, stdClass given, called in /tmp/t7/tt/s.php on line 11
B b(): Argument #1 ($v) must be of type bool, stdClass given, called in /tmp/t7/tt/s.php on line 12
SP f(): Argument #1 ($x) must be of type int, stdClass given, called in /tmp/t7/tt/s.php on line 13
N f(): Argument #2 ($y) must be of type string, stdClass given, called in /tmp/t7/tt/s.php on line 14
second
f(): Argument #1 ($x) must be of type int, null given, called in /tmp/t7/tt/s.php on line 17
"#);
}

/// Closures invoked in place and first-class callables keep the `try` that catches their
/// parameter `TypeError`, and an inherited method is named after the class that declares it.
#[test]
fn test_scalar_parameter_checks_in_closures_and_inherited_methods_match_php() {
    check(r#"<?php
function a(mixed $v) { $r = 0; try { $r = (function (int $x) { return $x; })($v); } catch (TypeError $e) { echo "caught a\n"; } finally { echo "fin\n"; } return $r; }
var_dump(a([1]));
function b(mixed $v) { try { $r = (static fn(bool $x) => $x)($v); var_dump($r); } catch (Throwable $e) { echo "caught b\n"; } }
b([1]); b(2);
function c(mixed $v) { try { (function (int $x) {})($v); echo "ok c\n"; } catch (TypeError $e) { echo "caught c\n"; } }
c("x"); c("5");
function fi(int $x): int { return $x + 1; }
function d(mixed $v) { $f = fi(...); try { echo $f($v), "\n"; } catch (TypeError $e) { echo "caught d\n"; } }
d("x"); d(" 4");
class P { function m(int $a) { return $a; } }
class C extends P {}
function g(mixed $v) { try { (new C)->m($v); } catch (TypeError $e) { echo $e->getMessage() === "P::m(): Argument #1 (\$a) must be of type int, array given, called in " . __FILE__ . " on line 13" ? "named P\n" : $e->getMessage() . "\n"; } }
g([1]);
"#, r#"caught a
fin
int(0)
caught b
bool(true)
caught c
ok c
caught d
5
named P
"#);
}
