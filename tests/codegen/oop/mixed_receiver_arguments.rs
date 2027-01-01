//! Purpose:
//! End-to-end tests of argument binding when the callee is only known at run time: method calls
//! on a `mixed` receiver, variable function names and callable arrays.
//!
//! Called from:
//! - `cargo test --test codegen_tests_oop mixed_receiver_arguments`.
//!
//! Key details:
//! - Every expected output was produced by php 8.5.
//! - Messages are cut before `, called in`, which names the fixture's path.

use crate::support::*;

/// A call on a receiver of unknown class converts or refuses each argument as the method found at
/// run time declares, under the weak mode.
#[test]
fn test_weak_arguments_bind_to_the_found_class() {
    let out = compile_and_run(r##"<?php
function why($e) { echo explode(', called', $e->getMessage())[0], "\n"; }
class A {
 public function i(int $a) { var_dump($a); } public function f(float $a) { var_dump($a); }
 public function s(string $a) { var_dump($a); } public function b(bool $a) { var_dump($a); }
 public function ni(?int $a) { var_dump($a); } public function u(int|string $a) { var_dump($a); }
 public function ar(array $a) { var_dump($a); } public function m($a) { var_dump($a); }
}
class B { public function i(string $a) { var_dump($a); } }
$c = $argc > 5 ? 'B' : 'A'; $o = new $c;
foreach (['i','f','s','b','ni','u','ar'] as $m) { echo "-- $m\n"; }
function t($f) { try { $f(); } catch (TypeError $e) { echo explode(', called', $e->getMessage())[0], "\n"; } }
t(function() use ($o) { $o->i("12"); }); t(function() use ($o) { $o->i("x"); }); t(function() use ($o) { $o->i(3.0); }); t(function() use ($o) { $o->i(true); }); t(function() use ($o) { $o->i(null); }); t(function() use ($o) { $o->i([1]); }); t(function() use ($o) { $o->i(new B); });
t(function() use ($o) { $o->f("1.5"); }); t(function() use ($o) { $o->f("x"); }); t(function() use ($o) { $o->f(3); }); t(function() use ($o) { $o->f(true); }); t(function() use ($o) { $o->f(null); }); t(function() use ($o) { $o->f([1]); });
t(function() use ($o) { $o->s(12); }); t(function() use ($o) { $o->s(1.5); }); t(function() use ($o) { $o->s(true); }); t(function() use ($o) { $o->s(null); }); t(function() use ($o) { $o->s([1]); }); t(function() use ($o) { $o->s(new B); });
t(function() use ($o) { $o->b("x"); }); t(function() use ($o) { $o->b(0); }); t(function() use ($o) { $o->b(1.5); }); t(function() use ($o) { $o->b(null); }); t(function() use ($o) { $o->b([1]); });
t(function() use ($o) { $o->ni("12"); }); t(function() use ($o) { $o->ni("x"); }); t(function() use ($o) { $o->ni(null); }); t(function() use ($o) { $o->ni([1]); });
t(function() use ($o) { $o->u("12"); }); t(function() use ($o) { $o->u(3.0); }); t(function() use ($o) { $o->u([1]); });
t(function() use ($o) { $o->ar("x"); }); t(function() use ($o) { $o->ar(3); }); t(function() use ($o) { $o->ar(null); });
"##);
    assert_eq!(out, r##"-- i
-- f
-- s
-- b
-- ni
-- u
-- ar
int(12)
A::i(): Argument #1 ($a) must be of type int, string given
int(3)
int(1)
A::i(): Argument #1 ($a) must be of type int, null given
A::i(): Argument #1 ($a) must be of type int, array given
A::i(): Argument #1 ($a) must be of type int, B given
float(1.5)
A::f(): Argument #1 ($a) must be of type float, string given
float(3)
float(1)
A::f(): Argument #1 ($a) must be of type float, null given
A::f(): Argument #1 ($a) must be of type float, array given
string(2) "12"
string(3) "1.5"
string(1) "1"
A::s(): Argument #1 ($a) must be of type string, null given
A::s(): Argument #1 ($a) must be of type string, array given
A::s(): Argument #1 ($a) must be of type string, B given
bool(true)
bool(false)
bool(true)
A::b(): Argument #1 ($a) must be of type bool, null given
A::b(): Argument #1 ($a) must be of type bool, array given
int(12)
A::ni(): Argument #1 ($a) must be of type ?int, string given
NULL
A::ni(): Argument #1 ($a) must be of type ?int, array given
string(2) "12"
int(3)
A::u(): Argument #1 ($a) must be of type string|int, array given
A::ar(): Argument #1 ($a) must be of type array, string given
A::ar(): Argument #1 ($a) must be of type array, int given
A::ar(): Argument #1 ($a) must be of type array, null given
"##);
}

/// The same bindings under `strict_types=1`: nothing but `int` to `float` converts, every refusal
/// names the method found, its parameter and the value's type.
#[test]
fn test_strict_arguments_bind_to_the_found_class() {
    let out = compile_and_run(r##"<?php
declare(strict_types=1);
function why($e) { echo explode(', called', $e->getMessage())[0], "\n"; }
interface Ifc {} class P implements Ifc {} class Q extends P implements Stringable { function __toString(): string { return "q"; } }
enum E: string { case A = 'a'; }
class A {
  function i(int $a) { var_dump($a); } function f(float $a) { var_dump($a); } function s(string $a) { var_dump($a); }
  function b(bool $a) { var_dump($a); } function ni(?int $a) { var_dump($a); } function nf(?float $a) { var_dump($a); }
  function u(int|string $a) { var_dump($a); } function uf(float|string $a) { var_dump($a); }
  function bf(string|false $a) { var_dump($a); }
  function ar(array $a) { var_dump(count($a)); } function it(iterable $a) { echo gettype($a), "\n"; }
  function o(object $a) { echo get_class($a), "\n"; } function ifc(Ifc $a) { echo get_class($a), "\n"; }
  function nifc(?Ifc $a = null) { echo $a === null ? 'null' : get_class($a), "\n"; }
  function c(callable $a) { echo $a("xyz"), "\n"; } function cl(Closure $a) { echo $a("xyz"), "\n"; }
  function e(E $a) { echo $a->name, "\n"; } function v(int ...$a) { var_dump($a); } function vs(string $x, Ifc ...$a) { echo $x, count($a), "\n"; }
  function pq(P|E $a) { echo get_class($a), "\n"; } function se(self $a) { echo get_class($a), "\n"; }
  function tr(Traversable $a) { echo get_class($a), "\n"; }
}
class B { function i(string $a) { echo "B:"; var_dump($a); } function zz() {} }
function o($x): mixed { return $x; }
$vals = [1, 1.5, 2.0, "12", "abc", "", true, false, null, [1, 2], new P, new Q, E::A, fn($x) => strtoupper($x), 'strrev', new ArrayIterator([1]), new A];
$a = o(new A);
foreach ($vals as $k => $v) { echo $k, ' ';
  try { $a->i($v); } catch (TypeError $e) { why($e); }
  try { $a->f($v); } catch (TypeError $e) { why($e); }
  try { $a->s($v); } catch (TypeError $e) { why($e); }
  try { $a->b($v); } catch (TypeError $e) { why($e); }
  try { $a->nf($v); } catch (TypeError $e) { why($e); }
  try { $a->uf($v); } catch (TypeError $e) { why($e); }
  try { $a->bf($v); } catch (TypeError $e) { why($e); }
  try { $a->it($v); } catch (TypeError $e) { why($e); }
  try { $a->o($v); } catch (TypeError $e) { why($e); }
  try { $a->ifc($v); } catch (TypeError $e) { why($e); }
  try { $a->nifc($v); } catch (TypeError $e) { why($e); }
  try { $a->c($v); } catch (TypeError $e) { why($e); }
  try { $a->cl($v); } catch (TypeError $e) { why($e); }
  try { $a->e($v); } catch (TypeError $e) { why($e); }
  try { $a->v(1, $v); } catch (TypeError $e) { why($e); }
  try { $a->vs("x", $v, $v); } catch (TypeError $e) { why($e); }
  try { $a->pq($v); } catch (TypeError $e) { why($e); }
  try { $a->se($v); } catch (TypeError $e) { why($e); }
  try { $a->tr($v); } catch (TypeError $e) { why($e); }
}
$a->nifc(); $b = o(new B); $b->i("s"); try { $b->i(4); } catch (TypeError $e) { why($e); }
"##);
    assert_eq!(out, r##"0 int(1)
float(1)
A::s(): Argument #1 ($a) must be of type string, int given
A::b(): Argument #1 ($a) must be of type bool, int given
float(1)
float(1)
A::bf(): Argument #1 ($a) must be of type string|false, int given
A::it(): Argument #1 ($a) must be of type Traversable|array, int given
A::o(): Argument #1 ($a) must be of type object, int given
A::ifc(): Argument #1 ($a) must be of type Ifc, int given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, int given
A::c(): Argument #1 ($a) must be of type callable, int given
A::cl(): Argument #1 ($a) must be of type Closure, int given
A::e(): Argument #1 ($a) must be of type E, int given
array(2) {
  [0]=>
  int(1)
  [1]=>
  int(1)
}
A::vs(): Argument #2 must be of type Ifc, int given
A::pq(): Argument #1 ($a) must be of type P|E, int given
A::se(): Argument #1 ($a) must be of type A, int given
A::tr(): Argument #1 ($a) must be of type Traversable, int given
1 A::i(): Argument #1 ($a) must be of type int, float given
float(1.5)
A::s(): Argument #1 ($a) must be of type string, float given
A::b(): Argument #1 ($a) must be of type bool, float given
float(1.5)
float(1.5)
A::bf(): Argument #1 ($a) must be of type string|false, float given
A::it(): Argument #1 ($a) must be of type Traversable|array, float given
A::o(): Argument #1 ($a) must be of type object, float given
A::ifc(): Argument #1 ($a) must be of type Ifc, float given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, float given
A::c(): Argument #1 ($a) must be of type callable, float given
A::cl(): Argument #1 ($a) must be of type Closure, float given
A::e(): Argument #1 ($a) must be of type E, float given
A::v(): Argument #2 must be of type int, float given
A::vs(): Argument #2 must be of type Ifc, float given
A::pq(): Argument #1 ($a) must be of type P|E, float given
A::se(): Argument #1 ($a) must be of type A, float given
A::tr(): Argument #1 ($a) must be of type Traversable, float given
2 A::i(): Argument #1 ($a) must be of type int, float given
float(2)
A::s(): Argument #1 ($a) must be of type string, float given
A::b(): Argument #1 ($a) must be of type bool, float given
float(2)
float(2)
A::bf(): Argument #1 ($a) must be of type string|false, float given
A::it(): Argument #1 ($a) must be of type Traversable|array, float given
A::o(): Argument #1 ($a) must be of type object, float given
A::ifc(): Argument #1 ($a) must be of type Ifc, float given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, float given
A::c(): Argument #1 ($a) must be of type callable, float given
A::cl(): Argument #1 ($a) must be of type Closure, float given
A::e(): Argument #1 ($a) must be of type E, float given
A::v(): Argument #2 must be of type int, float given
A::vs(): Argument #2 must be of type Ifc, float given
A::pq(): Argument #1 ($a) must be of type P|E, float given
A::se(): Argument #1 ($a) must be of type A, float given
A::tr(): Argument #1 ($a) must be of type Traversable, float given
3 A::i(): Argument #1 ($a) must be of type int, string given
A::f(): Argument #1 ($a) must be of type float, string given
string(2) "12"
A::b(): Argument #1 ($a) must be of type bool, string given
A::nf(): Argument #1 ($a) must be of type ?float, string given
string(2) "12"
string(2) "12"
A::it(): Argument #1 ($a) must be of type Traversable|array, string given
A::o(): Argument #1 ($a) must be of type object, string given
A::ifc(): Argument #1 ($a) must be of type Ifc, string given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, string given
A::c(): Argument #1 ($a) must be of type callable, string given
A::cl(): Argument #1 ($a) must be of type Closure, string given
A::e(): Argument #1 ($a) must be of type E, string given
A::v(): Argument #2 must be of type int, string given
A::vs(): Argument #2 must be of type Ifc, string given
A::pq(): Argument #1 ($a) must be of type P|E, string given
A::se(): Argument #1 ($a) must be of type A, string given
A::tr(): Argument #1 ($a) must be of type Traversable, string given
4 A::i(): Argument #1 ($a) must be of type int, string given
A::f(): Argument #1 ($a) must be of type float, string given
string(3) "abc"
A::b(): Argument #1 ($a) must be of type bool, string given
A::nf(): Argument #1 ($a) must be of type ?float, string given
string(3) "abc"
string(3) "abc"
A::it(): Argument #1 ($a) must be of type Traversable|array, string given
A::o(): Argument #1 ($a) must be of type object, string given
A::ifc(): Argument #1 ($a) must be of type Ifc, string given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, string given
A::c(): Argument #1 ($a) must be of type callable, string given
A::cl(): Argument #1 ($a) must be of type Closure, string given
A::e(): Argument #1 ($a) must be of type E, string given
A::v(): Argument #2 must be of type int, string given
A::vs(): Argument #2 must be of type Ifc, string given
A::pq(): Argument #1 ($a) must be of type P|E, string given
A::se(): Argument #1 ($a) must be of type A, string given
A::tr(): Argument #1 ($a) must be of type Traversable, string given
5 A::i(): Argument #1 ($a) must be of type int, string given
A::f(): Argument #1 ($a) must be of type float, string given
string(0) ""
A::b(): Argument #1 ($a) must be of type bool, string given
A::nf(): Argument #1 ($a) must be of type ?float, string given
string(0) ""
string(0) ""
A::it(): Argument #1 ($a) must be of type Traversable|array, string given
A::o(): Argument #1 ($a) must be of type object, string given
A::ifc(): Argument #1 ($a) must be of type Ifc, string given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, string given
A::c(): Argument #1 ($a) must be of type callable, string given
A::cl(): Argument #1 ($a) must be of type Closure, string given
A::e(): Argument #1 ($a) must be of type E, string given
A::v(): Argument #2 must be of type int, string given
A::vs(): Argument #2 must be of type Ifc, string given
A::pq(): Argument #1 ($a) must be of type P|E, string given
A::se(): Argument #1 ($a) must be of type A, string given
A::tr(): Argument #1 ($a) must be of type Traversable, string given
6 A::i(): Argument #1 ($a) must be of type int, true given
A::f(): Argument #1 ($a) must be of type float, true given
A::s(): Argument #1 ($a) must be of type string, true given
bool(true)
A::nf(): Argument #1 ($a) must be of type ?float, true given
A::uf(): Argument #1 ($a) must be of type string|float, true given
A::bf(): Argument #1 ($a) must be of type string|false, true given
A::it(): Argument #1 ($a) must be of type Traversable|array, true given
A::o(): Argument #1 ($a) must be of type object, true given
A::ifc(): Argument #1 ($a) must be of type Ifc, true given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, true given
A::c(): Argument #1 ($a) must be of type callable, true given
A::cl(): Argument #1 ($a) must be of type Closure, true given
A::e(): Argument #1 ($a) must be of type E, true given
A::v(): Argument #2 must be of type int, true given
A::vs(): Argument #2 must be of type Ifc, true given
A::pq(): Argument #1 ($a) must be of type P|E, true given
A::se(): Argument #1 ($a) must be of type A, true given
A::tr(): Argument #1 ($a) must be of type Traversable, true given
7 A::i(): Argument #1 ($a) must be of type int, false given
A::f(): Argument #1 ($a) must be of type float, false given
A::s(): Argument #1 ($a) must be of type string, false given
bool(false)
A::nf(): Argument #1 ($a) must be of type ?float, false given
A::uf(): Argument #1 ($a) must be of type string|float, false given
bool(false)
A::it(): Argument #1 ($a) must be of type Traversable|array, false given
A::o(): Argument #1 ($a) must be of type object, false given
A::ifc(): Argument #1 ($a) must be of type Ifc, false given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, false given
A::c(): Argument #1 ($a) must be of type callable, false given
A::cl(): Argument #1 ($a) must be of type Closure, false given
A::e(): Argument #1 ($a) must be of type E, false given
A::v(): Argument #2 must be of type int, false given
A::vs(): Argument #2 must be of type Ifc, false given
A::pq(): Argument #1 ($a) must be of type P|E, false given
A::se(): Argument #1 ($a) must be of type A, false given
A::tr(): Argument #1 ($a) must be of type Traversable, false given
8 A::i(): Argument #1 ($a) must be of type int, null given
A::f(): Argument #1 ($a) must be of type float, null given
A::s(): Argument #1 ($a) must be of type string, null given
A::b(): Argument #1 ($a) must be of type bool, null given
NULL
A::uf(): Argument #1 ($a) must be of type string|float, null given
A::bf(): Argument #1 ($a) must be of type string|false, null given
A::it(): Argument #1 ($a) must be of type Traversable|array, null given
A::o(): Argument #1 ($a) must be of type object, null given
A::ifc(): Argument #1 ($a) must be of type Ifc, null given
null
A::c(): Argument #1 ($a) must be of type callable, null given
A::cl(): Argument #1 ($a) must be of type Closure, null given
A::e(): Argument #1 ($a) must be of type E, null given
A::v(): Argument #2 must be of type int, null given
A::vs(): Argument #2 must be of type Ifc, null given
A::pq(): Argument #1 ($a) must be of type P|E, null given
A::se(): Argument #1 ($a) must be of type A, null given
A::tr(): Argument #1 ($a) must be of type Traversable, null given
9 A::i(): Argument #1 ($a) must be of type int, array given
A::f(): Argument #1 ($a) must be of type float, array given
A::s(): Argument #1 ($a) must be of type string, array given
A::b(): Argument #1 ($a) must be of type bool, array given
A::nf(): Argument #1 ($a) must be of type ?float, array given
A::uf(): Argument #1 ($a) must be of type string|float, array given
A::bf(): Argument #1 ($a) must be of type string|false, array given
array
A::o(): Argument #1 ($a) must be of type object, array given
A::ifc(): Argument #1 ($a) must be of type Ifc, array given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, array given
A::c(): Argument #1 ($a) must be of type callable, array given
A::cl(): Argument #1 ($a) must be of type Closure, array given
A::e(): Argument #1 ($a) must be of type E, array given
A::v(): Argument #2 must be of type int, array given
A::vs(): Argument #2 must be of type Ifc, array given
A::pq(): Argument #1 ($a) must be of type P|E, array given
A::se(): Argument #1 ($a) must be of type A, array given
A::tr(): Argument #1 ($a) must be of type Traversable, array given
10 A::i(): Argument #1 ($a) must be of type int, P given
A::f(): Argument #1 ($a) must be of type float, P given
A::s(): Argument #1 ($a) must be of type string, P given
A::b(): Argument #1 ($a) must be of type bool, P given
A::nf(): Argument #1 ($a) must be of type ?float, P given
A::uf(): Argument #1 ($a) must be of type string|float, P given
A::bf(): Argument #1 ($a) must be of type string|false, P given
A::it(): Argument #1 ($a) must be of type Traversable|array, P given
P
P
P
A::c(): Argument #1 ($a) must be of type callable, P given
A::cl(): Argument #1 ($a) must be of type Closure, P given
A::e(): Argument #1 ($a) must be of type E, P given
A::v(): Argument #2 must be of type int, P given
x2
P
A::se(): Argument #1 ($a) must be of type A, P given
A::tr(): Argument #1 ($a) must be of type Traversable, P given
11 A::i(): Argument #1 ($a) must be of type int, Q given
A::f(): Argument #1 ($a) must be of type float, Q given
A::s(): Argument #1 ($a) must be of type string, Q given
A::b(): Argument #1 ($a) must be of type bool, Q given
A::nf(): Argument #1 ($a) must be of type ?float, Q given
A::uf(): Argument #1 ($a) must be of type string|float, Q given
A::bf(): Argument #1 ($a) must be of type string|false, Q given
A::it(): Argument #1 ($a) must be of type Traversable|array, Q given
Q
Q
Q
A::c(): Argument #1 ($a) must be of type callable, Q given
A::cl(): Argument #1 ($a) must be of type Closure, Q given
A::e(): Argument #1 ($a) must be of type E, Q given
A::v(): Argument #2 must be of type int, Q given
x2
Q
A::se(): Argument #1 ($a) must be of type A, Q given
A::tr(): Argument #1 ($a) must be of type Traversable, Q given
12 A::i(): Argument #1 ($a) must be of type int, E given
A::f(): Argument #1 ($a) must be of type float, E given
A::s(): Argument #1 ($a) must be of type string, E given
A::b(): Argument #1 ($a) must be of type bool, E given
A::nf(): Argument #1 ($a) must be of type ?float, E given
A::uf(): Argument #1 ($a) must be of type string|float, E given
A::bf(): Argument #1 ($a) must be of type string|false, E given
A::it(): Argument #1 ($a) must be of type Traversable|array, E given
E
A::ifc(): Argument #1 ($a) must be of type Ifc, E given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, E given
A::c(): Argument #1 ($a) must be of type callable, E given
A::cl(): Argument #1 ($a) must be of type Closure, E given
A
A::v(): Argument #2 must be of type int, E given
A::vs(): Argument #2 must be of type Ifc, E given
E
A::se(): Argument #1 ($a) must be of type A, E given
A::tr(): Argument #1 ($a) must be of type Traversable, E given
13 A::i(): Argument #1 ($a) must be of type int, Closure given
A::f(): Argument #1 ($a) must be of type float, Closure given
A::s(): Argument #1 ($a) must be of type string, Closure given
A::b(): Argument #1 ($a) must be of type bool, Closure given
A::nf(): Argument #1 ($a) must be of type ?float, Closure given
A::uf(): Argument #1 ($a) must be of type string|float, Closure given
A::bf(): Argument #1 ($a) must be of type string|false, Closure given
A::it(): Argument #1 ($a) must be of type Traversable|array, Closure given
Closure
A::ifc(): Argument #1 ($a) must be of type Ifc, Closure given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, Closure given
XYZ
XYZ
A::e(): Argument #1 ($a) must be of type E, Closure given
A::v(): Argument #2 must be of type int, Closure given
A::vs(): Argument #2 must be of type Ifc, Closure given
A::pq(): Argument #1 ($a) must be of type P|E, Closure given
A::se(): Argument #1 ($a) must be of type A, Closure given
A::tr(): Argument #1 ($a) must be of type Traversable, Closure given
14 A::i(): Argument #1 ($a) must be of type int, string given
A::f(): Argument #1 ($a) must be of type float, string given
string(6) "strrev"
A::b(): Argument #1 ($a) must be of type bool, string given
A::nf(): Argument #1 ($a) must be of type ?float, string given
string(6) "strrev"
string(6) "strrev"
A::it(): Argument #1 ($a) must be of type Traversable|array, string given
A::o(): Argument #1 ($a) must be of type object, string given
A::ifc(): Argument #1 ($a) must be of type Ifc, string given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, string given
zyx
A::cl(): Argument #1 ($a) must be of type Closure, string given
A::e(): Argument #1 ($a) must be of type E, string given
A::v(): Argument #2 must be of type int, string given
A::vs(): Argument #2 must be of type Ifc, string given
A::pq(): Argument #1 ($a) must be of type P|E, string given
A::se(): Argument #1 ($a) must be of type A, string given
A::tr(): Argument #1 ($a) must be of type Traversable, string given
15 A::i(): Argument #1 ($a) must be of type int, ArrayIterator given
A::f(): Argument #1 ($a) must be of type float, ArrayIterator given
A::s(): Argument #1 ($a) must be of type string, ArrayIterator given
A::b(): Argument #1 ($a) must be of type bool, ArrayIterator given
A::nf(): Argument #1 ($a) must be of type ?float, ArrayIterator given
A::uf(): Argument #1 ($a) must be of type string|float, ArrayIterator given
A::bf(): Argument #1 ($a) must be of type string|false, ArrayIterator given
object
ArrayIterator
A::ifc(): Argument #1 ($a) must be of type Ifc, ArrayIterator given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, ArrayIterator given
A::c(): Argument #1 ($a) must be of type callable, ArrayIterator given
A::cl(): Argument #1 ($a) must be of type Closure, ArrayIterator given
A::e(): Argument #1 ($a) must be of type E, ArrayIterator given
A::v(): Argument #2 must be of type int, ArrayIterator given
A::vs(): Argument #2 must be of type Ifc, ArrayIterator given
A::pq(): Argument #1 ($a) must be of type P|E, ArrayIterator given
A::se(): Argument #1 ($a) must be of type A, ArrayIterator given
ArrayIterator
16 A::i(): Argument #1 ($a) must be of type int, A given
A::f(): Argument #1 ($a) must be of type float, A given
A::s(): Argument #1 ($a) must be of type string, A given
A::b(): Argument #1 ($a) must be of type bool, A given
A::nf(): Argument #1 ($a) must be of type ?float, A given
A::uf(): Argument #1 ($a) must be of type string|float, A given
A::bf(): Argument #1 ($a) must be of type string|false, A given
A::it(): Argument #1 ($a) must be of type Traversable|array, A given
A
A::ifc(): Argument #1 ($a) must be of type Ifc, A given
A::nifc(): Argument #1 ($a) must be of type ?Ifc, A given
A::c(): Argument #1 ($a) must be of type callable, A given
A::cl(): Argument #1 ($a) must be of type Closure, A given
A::e(): Argument #1 ($a) must be of type E, A given
A::v(): Argument #2 must be of type int, A given
A::vs(): Argument #2 must be of type Ifc, A given
A::pq(): Argument #1 ($a) must be of type P|E, A given
A
A::tr(): Argument #1 ($a) must be of type Traversable, A given
null
B:string(1) "s"
B::i(): Argument #1 ($a) must be of type string, int given
"##);
}

/// `$name(2.5)` converts the scalar to the parameter's type instead of reinterpreting its bits.
#[test]
fn test_variable_function_converts_scalars() {
    let out = compile_and_run(r##"<?php
function why($e) { echo explode(', called', $e->getMessage())[0], "\n"; }
function f(int $a) { var_dump($a); } function fs(string $a) { var_dump($a); } function ff(float $a) { var_dump($a); } function fb(bool $a) { var_dump($a); }
$g = 'f'; $g("7"); $g(true); $g(4); $g(3.0);
$h = 'fs'; $h(2.5); $h(7); $h(true);
$i = 'ff'; $i(2); $i("3.5"); $j = 'fb'; $j(2); $j("a"); $j(0.0);
try { $g("zz"); } catch (TypeError $e) { why($e); }
try { $g([]); } catch (TypeError $e) { why($e); }
try { $h(new stdClass); } catch (TypeError $e) { why($e); }
"##);
    assert_eq!(out, r##"int(7)
int(1)
int(4)
int(3)
string(3) "2.5"
string(1) "7"
string(1) "1"
float(2)
float(3.5)
bool(true)
bool(true)
bool(false)
f(): Argument #1 ($a) must be of type int, string given
f(): Argument #1 ($a) must be of type int, array given
fs(): Argument #1 ($a) must be of type string, stdClass given
"##);
}

/// A property of an unknown object passed by reference is changed by the callee, whether the slot
/// is untyped, typed or dynamic.
#[test]
fn test_property_references_reach_the_callee() {
    let out = compile_and_run(r##"<?php
function why($e) { echo explode(', called', $e->getMessage())[0], "\n"; }
class P { public $p = "v"; public string $t = "t"; public int $i = 1; public $arr = [1]; }
function o($x): mixed { return $x; }
function f(string &$x) { $x .= "f"; }
function m(&$x) { $x .= "m"; }
function t() {
 $o = o(new P); f($o->p); echo $o->p, "\n"; f($o->t); echo $o->t, "\n"; m($o->p); echo $o->p, "\n"; m($o->t); echo $o->t, "\n";
 try { m($o->i); } catch (TypeError $e) { why($e); } echo $o->i, "\n";
 $o = o(new stdClass); m($o->p); echo $o->p, "\n";
}
t();
"##);
    assert_eq!(out, r##"vf
tf
vfm
tfm
Cannot assign string to reference held by property P::$i of type int
1
m
"##);
}

/// Both the receiver and the property's storage are boxed while the method takes `string &`.
#[test]
fn test_receiver_found_at_run_time_takes_property_references() {
    let out = compile_and_run(r##"<?php
function why($e) { echo explode(', called', $e->getMessage())[0], "\n"; }
class A { function s(string &$x, int $n) { $x .= $n; } function m(&$x) { $x .= "m"; } }
class P { public $p = "v"; public string $t = "t"; public int $i = 1; public static $s = "s"; }
function o($x): mixed { return $x; }
function t($a) { $o = new P; $a->s($o->p, 8); echo $o->p, "\n"; $a->s($o->t, 8); echo $o->t, "\n"; $a->s(P::$s, 8); echo P::$s, "\n";  } t(o(new A));
"##);
    assert_eq!(out, r##"v8
t8
s8
"##);
}

/// An array element passed by reference through an unknown receiver keeps what the callee wrote.
#[test]
fn test_receiver_found_at_run_time_takes_element_references() {
    let out = compile_and_run(r##"<?php
function why($e) { echo explode(', called', $e->getMessage())[0], "\n"; }
class A { function s(string &$x, int $n) { $x .= $n; } function m(&$x) { $x .= "m"; } }
function o($x): mixed { return $x; }
function a($a) { $h = ["k" => o("t"), "j" => 3]; $a->s($h["k"], 8); var_dump($h["k"]); }
function b(A $a) { $h = ["k" => o("t"), "j" => 3]; $a->s($h["k"], 8); var_dump($h["k"]); }
function c($a) { $h = ["k" => o("t"), "j" => 3]; $a->m($h["k"]); var_dump($h["k"]); }
function d($a) { $h = [o("t"), 3]; $a->s($h[0], 8); var_dump($h[0]); }
function e($a) { $h = ["k" => "t"]; $a->s($h["k"], 8); var_dump($h["k"]); }
$a = $argc > 9 ? 3 : new A;
a($a); b(new A); c($a); d($a); e($a);
"##);
    assert_eq!(out, r##"string(2) "t8"
string(2) "t8"
string(2) "tm"
string(2) "t8"
string(2) "t8"
"##);
}

/// A property another reference shares is changed for both names.
#[test]
fn test_a_reference_already_taken_is_followed() {
    let out = compile_and_run(r##"<?php
function why($e) { echo explode(', called', $e->getMessage())[0], "\n"; }
class A { function s(string &$x, int $n) { var_dump($x); $x .= $n; } }
class P { public $p = "v"; }
function o($x): mixed { return $x; }
function a($a) { $o = new P; $r2=&$o->p; $a->s($r2, 8); var_dump($r2, $o->p); }
function b($a) { $o = new P; $o->p = o("w"); $a->s($o->p, 8); var_dump($o->p); }
function c($a) { $o = new P; $o->p .= "w"; $a->s($o->p, 8); var_dump($o->p); }
function d($a) { $o = new P; $r2=&$o->p; $f = [$a, 's']; $f($r2, 8); var_dump($r2, $o->p); }
$a = $argc > 9 ? 3 : new A;
a($a); b($a); c($a); d($a);
"##);
    assert_eq!(out, r##"string(1) "v"
string(2) "v8"
string(2) "v8"
string(1) "w"
string(2) "w8"
string(2) "vw"
string(3) "vw8"
string(1) "v"
string(2) "v8"
string(2) "v8"
"##);
}

/// Binding a boxed value to a concrete by-reference parameter separates it from the variables it
/// was assigned to, and converts it to the declared type.
#[test]
fn test_a_shared_value_is_not_changed_for_its_other_holders() {
    let out = compile_and_run(r##"<?php
function why($e) { echo explode(', called', $e->getMessage())[0], "\n"; }
class A { function s(string &$x, $n) { $x .= $n; } function i(int &$x) { $x += 2; } function ob(ArrayObject &$x) { $x = new ArrayObject([7]); } function ar(array &$x) { $x[] = 1; } }
class P { public $p = "v"; public $q; }
function o($x): mixed { return $x; }
function a($a) { $w = o("w"); $o = new P; $o->p = $w; $z = [$w]; $a->s($o->p, 8); var_dump($o->p, $w, $z); }
function b($a) { $o = new P; $o->p = o(5); $a->s($o->p, 8); var_dump($o->p); $o->p = o("12"); $a->i($o->p); var_dump($o->p); }
function c($a) { $o = new P; $o->p = new ArrayObject; $k = $o->p; $a->ob($o->p); var_dump(count($o->p), count($k)); $o->q = [3]; $m = $o->q; $a->ar($o->q); var_dump($o->q, $m); }
function d($a) { $w = o("w"); $v = $w; $r = &$v; $f = [$a, 's']; $f($r, 8); var_dump($v, $w); $h = [o("k"), 1]; $g = $h; $a->s($h[0], 8); var_dump($h, $g); }
$a = $argc > 9 ? 3 : new A;
a($a); b($a); c($a); d($a);
"##);
    assert_eq!(out, r##"string(2) "w8"
string(1) "w"
array(1) {
  [0]=>
  string(1) "w"
}
string(2) "58"
int(14)
int(1)
int(0)
array(2) {
  [0]=>
  int(3)
  [1]=>
  int(1)
}
array(1) {
  [0]=>
  int(3)
}
string(2) "w8"
string(1) "w"
array(2) {
  [0]=>
  string(2) "k8"
  [1]=>
  int(1)
}
array(2) {
  [0]=>
  string(1) "k"
  [1]=>
  int(1)
}
"##);
}

/// Each value is converted in place or refused, through an unknown receiver, a variable and a
/// callable array.
#[test]
fn test_reference_arguments_are_checked_and_converted() {
    let out = compile_and_run(r##"<?php
function why($e) { echo explode(', called', $e->getMessage())[0], "\n"; }
class Q { public $q = "q"; }
class T { function t(string &$x) { $x .= "t"; } }
function o($x): mixed { return $x; }
function one($a, $v) { try { $a->t($v->q); var_dump($v->q); } catch (Error $e) { why($e); } }
function two($a, $v) { try { $w = o($v); $a->t($w); var_dump($w); } catch (Error $e) { why($e); } }
function three($v) { try { $w = o($v); $f = [new T, 't']; $f($w); var_dump($w); } catch (Error $e) { why($e); } }
$a = $argc > 9 ? 3 : new T;
foreach ([1.5, true, "s", null, [1], new T, 7] as $x) { $q = new Q; $q->q = $x; one($a, o($q)); two($a, $x); three($x); }
"##);
    assert_eq!(out, r##"string(4) "1.5t"
string(4) "1.5t"
string(4) "1.5t"
string(2) "1t"
string(2) "1t"
string(2) "1t"
string(2) "st"
string(2) "st"
string(2) "st"
T::t(): Argument #1 ($x) must be of type string, null given
T::t(): Argument #1 ($x) must be of type string, null given
T::t(): Argument #1 ($x) must be of type string, null given
T::t(): Argument #1 ($x) must be of type string, array given
T::t(): Argument #1 ($x) must be of type string, array given
T::t(): Argument #1 ($x) must be of type string, array given
T::t(): Argument #1 ($x) must be of type string, T given
T::t(): Argument #1 ($x) must be of type string, T given
T::t(): Argument #1 ($x) must be of type string, T given
string(2) "7t"
string(2) "7t"
string(2) "7t"
"##);
}

/// A readonly or by-value property argument still calls the method: no reference is required.
#[test]
fn test_a_property_without_a_cell_is_passed_by_value() {
    let out = compile_and_run(r##"<?php
function why($e) { echo explode(', called', $e->getMessage())[0], "\n"; }
class R { public function __construct(public readonly string $ro = "ro", private $pv = "pv") {} }
class B2 { function s(&$x) { $x .= "b"; } }
class V2 { function s($x) { echo "v:", $x, "\n"; } }
class Q { public $q = "q"; }
function o($x): mixed { return $x; }
function f($a, $r) { try { $a->s($r->ro); } catch (Error $e) { why($e); } }
f(new V2, o(new R)); f(new V2, o(new R));
function g2($a, $r) { try { $a->s($r->pv); } catch (Error $e) { why($e); } }
g2(new V2, o(new R));
function h($a, $r) { try { $a->s($r->q); echo $r->q, "\n"; } catch (Error $e) { why($e); } }
h(new V2, o(new Q)); h(new B2, o(new Q)); h(new B2, o((object)['q' => 'std']));
function arr($a, $v) { try { $a->t($v->q); var_dump($v->q); } catch (Error $e) { why($e); } }
class T { function t(string &$x) { $x .= "t"; } }
$q = new Q; $q->q = [1]; arr(new T, o($q)); $q->q = 1.5; arr(new T, $q); $q->q = true; arr(new T, $q); $q->q = null; arr(new T, $q); $q->q = new T; arr(new T, $q);
"##);
    assert_eq!(out, r##"v:ro
v:ro
Cannot access private property R::$pv
v:q
q
qb
stdb
T::t(): Argument #1 ($x) must be of type string, array given
string(4) "1.5t"
string(2) "1t"
T::t(): Argument #1 ($x) must be of type string, null given
T::t(): Argument #1 ($x) must be of type string, T given
"##);
}

/// Binding a shared, converted or reassigned property by reference in a loop frees every box it
/// replaces.
#[test]
fn test_reference_arguments_do_not_leak() {
    let out = compile_and_run(r##"<?php
class A { function s(string &$x, $n) { $x .= $n; } function m(&$x) { $x = [$x]; } }
class P { public $p = "v"; public readonly array $ro; function __construct() { $this->ro = [str_repeat("r", 3)]; } }
class V2 { function m($x) { return count($x); } function s($x, $n) {} }
function o($x): mixed { return $x; }
function once($a, $v, $i) { $o = o(new P); $o->p = o(str_repeat("w", 40) . $i); $k = $o->p; $a->s($o->p, $i); $a->m($o->p); $v->m($o->ro); $o->p = $i; $a->s($o->p, 8); }
$a = new A; $v = new V2;
for ($i = 0; $i < 50; $i++) once($a, $v, $i);
gc_collect_cycles(); $m = memory_get_usage();
for ($i = 0; $i < 20000; $i++) once($a, $v, $i);
gc_collect_cycles(); echo memory_get_usage() - $m < 20000 ? "flat\n" : "leak " . (memory_get_usage() - $m) . "\n";
"##);
    assert_eq!(out, "flat\n");
}

/// php checks a `callable` parameter inside the callee: a non-public method of its own class is
/// accepted from anywhere, one of another class is refused. Symfony's `ErrorHandler::register()`
/// passes `[$handler, 'renderException']`, a private method, on a receiver of unknown class.
#[test]
fn test_callable_arguments_are_judged_in_the_class_of_the_callee() {
    let out = compile_and_run(r##"<?php
class K {
    public function set(?callable $h) { echo $h === null ? "null\n" : ($h)() . "\n"; }
    public static function make(): mixed { $k = new self; $k->set([$k, 'priv']); return $k; }
    private function priv() { return "priv"; }
    protected static function prot() { return "prot"; }
}
class M { private function priv() { return 1; } public function pub() { return "pub"; } }
$k = K::make(); $m = new M;
foreach ([[$k, 'priv'], [$k, 'prot'], ['K', 'prot'], 'K::prot', [$m, 'pub'], [$m, 'priv'], null] as $c) {
    try { call_user_func([$k, 'set'], $c); } catch (TypeError $e) { echo explode(', called', $e->getMessage())[0], "\n"; }
    try { $k->set($c); } catch (TypeError $e) { echo explode(', called', $e->getMessage())[0], "\n"; }
}
"##);
    assert_eq!(out, r##"priv
priv
priv
prot
prot
prot
prot
prot
prot
pub
pub
K::set(): Argument #1 ($h) must be of type ?callable, array given
K::set(): Argument #1 ($h) must be of type ?callable, array given
null
null
"##);
}

/// Non-public instance and static methods, as arrays and `Class::method` names, through direct
/// calls, unknown receivers, static calls, variadics, unions, free functions and callbacks.
#[test]
fn test_callable_parameter_scope_matches_php_for_every_call_form() {
    let out = compile_and_run(r##"<?php
class T {}
class K {
    private function priv() { return "priv"; }
    private static function sp() { return "sp"; }
    protected static function prot() { return "prot"; }
    public function set(callable $h, T $b) { return $h(); }
    public function uni(callable|int|null $h, T $b) { return is_int($h) ? $h : $h(); }
    public function all(callable ...$h) { foreach ($h as $f) echo $f(), " "; echo "\n"; }
    public static function st(callable $h) { return $h(); }
    public function who($h) { return var_export(is_callable($h), true); }
    public function str(string $h) { return var_export(is_callable($h), true); }
    public function lit() { var_dump(is_callable('K::sp'), is_callable('\K::SP'), is_callable('L::sp'), is_callable('M::priv'), is_callable('K::nope')); }
}
class L extends K { private function own() { return "own"; } public function up(callable $c) { return $c(); } }
class M { private function priv() { return 1; } private static function sp() {} }
function f(callable $h) { return $h(); }
function pick(int $i): mixed { return $i === 0 ? new K : new L; }
$k = new K; $l = new L; $m = new M; $b = $argc > 0 ? new T : null;
$cases = [[$k,'priv'],[$l,'priv'],[$k,'sp'],['K','sp'],['\K','sp'],'K::sp','\K::sp','k::SP',['L','sp'],'L::prot',[$l,'own'],[$m,'priv'],'M::sp','K::','::sp',':','nope'];
foreach ($cases as $i => $c) {
    echo "-- $i\n";
    $o = pick($i % 2);
    foreach ([fn() => $k->set($c, $b), fn() => $o->set($c, $b), fn() => $o->uni($c, $b), fn() => K::st($c), fn() => $l->up($c),
              fn() => f($c), fn() => call_user_func('K::st', $c), fn() => call_user_func_array([$o, 'set'], [$c, $b]),
              fn() => $k->who($c), fn() => is_string($c) ? $k->str($c) : '-', fn() => var_export(is_callable($c), true)] as $t) {
        try { echo $t(), "\n"; } catch (Throwable $e) { echo get_class($e), ' ', msg($e), "\n"; }
    }
    try { $o->all('phpversion' ? 'f2' : '', $c); } catch (Throwable $e) { echo msg($e), "\n"; }
}
function f2() { return "f2"; }
$k->lit(); $l->lit();
class P { public function run() { $s = fn($c) => is_callable($c); $g = function (callable $c) { return $c(); };
  foreach (['P::z', [$this,'y']] as $c) { var_dump($s($c)); echo $g($c), call_user_func($g, $c), "\n"; } return $g; }
  private static function z() { return "z"; } private function y() { return "y"; } }
$g = (new P)->run(); $u = Closure::bind(function ($c) { return is_callable($c); }, null, $argc > 0 ? 'P' : 'K');
var_dump($u('P::z'), $u('K::sp'), $u(['P','z']));
function msg(Throwable $e): string { $p = strpos($e->getMessage(), ', called in'); return $p === false ? $e->getMessage() : substr($e->getMessage(), 0, $p); }
"##);
    assert_eq!(out, r##"-- 0
priv
priv
priv
priv
TypeError L::up(): Argument #1 ($c) must be of type callable, array given
TypeError f(): Argument #1 ($h) must be of type callable, array given
priv
priv
true
-
false
f2 priv 
-- 1
priv
priv
priv
priv
TypeError L::up(): Argument #1 ($c) must be of type callable, array given
TypeError f(): Argument #1 ($h) must be of type callable, array given
priv
priv
true
-
false
f2 priv 
-- 2
sp
sp
sp
sp
TypeError L::up(): Argument #1 ($c) must be of type callable, array given
TypeError f(): Argument #1 ($h) must be of type callable, array given
sp
sp
true
-
false
f2 sp 
-- 3
sp
sp
sp
sp
TypeError L::up(): Argument #1 ($c) must be of type callable, array given
TypeError f(): Argument #1 ($h) must be of type callable, array given
sp
sp
true
-
false
f2 sp 
-- 4
sp
sp
sp
sp
TypeError L::up(): Argument #1 ($c) must be of type callable, array given
TypeError f(): Argument #1 ($h) must be of type callable, array given
sp
sp
true
-
false
f2 sp 
-- 5
sp
sp
sp
sp
TypeError L::up(): Argument #1 ($c) must be of type callable, string given
TypeError f(): Argument #1 ($h) must be of type callable, string given
sp
sp
true
true
false
f2 sp 
-- 6
sp
sp
sp
sp
TypeError L::up(): Argument #1 ($c) must be of type callable, string given
TypeError f(): Argument #1 ($h) must be of type callable, string given
sp
sp
true
true
false
f2 sp 
-- 7
sp
sp
sp
sp
TypeError L::up(): Argument #1 ($c) must be of type callable, string given
TypeError f(): Argument #1 ($h) must be of type callable, string given
sp
sp
true
true
false
f2 sp 
-- 8
sp
sp
sp
sp
TypeError L::up(): Argument #1 ($c) must be of type callable, array given
TypeError f(): Argument #1 ($h) must be of type callable, array given
sp
sp
true
-
false
f2 sp 
-- 9
prot
prot
prot
prot
prot
TypeError f(): Argument #1 ($h) must be of type callable, string given
prot
prot
true
true
false
f2 prot 
-- 10
TypeError K::set(): Argument #1 ($h) must be of type callable, array given
TypeError K::set(): Argument #1 ($h) must be of type callable, array given
TypeError K::uni(): Argument #1 ($h) must be of type callable|int|null, array given
TypeError K::st(): Argument #1 ($h) must be of type callable, array given
own
TypeError f(): Argument #1 ($h) must be of type callable, array given
TypeError K::st(): Argument #1 ($h) must be of type callable, array given
TypeError K::set(): Argument #1 ($h) must be of type callable, array given
false
-
false
K::all(): Argument #2 must be of type callable, array given
-- 11
TypeError K::set(): Argument #1 ($h) must be of type callable, array given
TypeError K::set(): Argument #1 ($h) must be of type callable, array given
TypeError K::uni(): Argument #1 ($h) must be of type callable|int|null, array given
TypeError K::st(): Argument #1 ($h) must be of type callable, array given
TypeError L::up(): Argument #1 ($c) must be of type callable, array given
TypeError f(): Argument #1 ($h) must be of type callable, array given
TypeError K::st(): Argument #1 ($h) must be of type callable, array given
TypeError K::set(): Argument #1 ($h) must be of type callable, array given
false
-
false
K::all(): Argument #2 must be of type callable, array given
-- 12
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
TypeError K::uni(): Argument #1 ($h) must be of type callable|int|null, string given
TypeError K::st(): Argument #1 ($h) must be of type callable, string given
TypeError L::up(): Argument #1 ($c) must be of type callable, string given
TypeError f(): Argument #1 ($h) must be of type callable, string given
TypeError K::st(): Argument #1 ($h) must be of type callable, string given
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
false
false
false
K::all(): Argument #2 must be of type callable, string given
-- 13
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
TypeError K::uni(): Argument #1 ($h) must be of type callable|int|null, string given
TypeError K::st(): Argument #1 ($h) must be of type callable, string given
TypeError L::up(): Argument #1 ($c) must be of type callable, string given
TypeError f(): Argument #1 ($h) must be of type callable, string given
TypeError K::st(): Argument #1 ($h) must be of type callable, string given
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
false
false
false
K::all(): Argument #2 must be of type callable, string given
-- 14
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
TypeError K::uni(): Argument #1 ($h) must be of type callable|int|null, string given
TypeError K::st(): Argument #1 ($h) must be of type callable, string given
TypeError L::up(): Argument #1 ($c) must be of type callable, string given
TypeError f(): Argument #1 ($h) must be of type callable, string given
TypeError K::st(): Argument #1 ($h) must be of type callable, string given
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
false
false
false
K::all(): Argument #2 must be of type callable, string given
-- 15
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
TypeError K::uni(): Argument #1 ($h) must be of type callable|int|null, string given
TypeError K::st(): Argument #1 ($h) must be of type callable, string given
TypeError L::up(): Argument #1 ($c) must be of type callable, string given
TypeError f(): Argument #1 ($h) must be of type callable, string given
TypeError K::st(): Argument #1 ($h) must be of type callable, string given
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
false
false
false
K::all(): Argument #2 must be of type callable, string given
-- 16
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
TypeError K::uni(): Argument #1 ($h) must be of type callable|int|null, string given
TypeError K::st(): Argument #1 ($h) must be of type callable, string given
TypeError L::up(): Argument #1 ($c) must be of type callable, string given
TypeError f(): Argument #1 ($h) must be of type callable, string given
TypeError K::st(): Argument #1 ($h) must be of type callable, string given
TypeError K::set(): Argument #1 ($h) must be of type callable, string given
false
false
false
K::all(): Argument #2 must be of type callable, string given
bool(true)
bool(true)
bool(true)
bool(false)
bool(false)
bool(true)
bool(true)
bool(true)
bool(false)
bool(false)
bool(true)
zz
bool(true)
yy
bool(true)
bool(false)
bool(true)
"##);
}

/// A closure bound to a class named only at run time answers `is_callable()` from that class,
/// static methods included.
#[test]
fn test_is_callable_in_a_closure_bound_to_a_runtime_scope() {
    let out = compile_and_run(r##"<?php
class P { private static function z() { return "z"; } private function y() { return "y"; } }
class K { private static function sp() {} }
$f = function ($c) { return is_callable($c); };
$u = Closure::bind($f, null, $argc > 0 ? 'P' : 'K');
var_dump($u([new P,'y']), $u(['P','z']), $u([new P,'z']), $u('P::z'), $u('K::sp'), $u(['K','sp']));
var_dump($f([new P,'y']), $f(['P','z']), $f('P::z'));
"##);
    assert_eq!(out, r##"bool(true)
bool(true)
bool(true)
bool(true)
bool(false)
bool(false)
bool(false)
bool(false)
bool(false)
"##);
}

/// A non-public static method taking a `callable` compiles: judging its parameter asks which
/// methods its own class reaches, itself included, and that question must not build its
/// descriptor again (the compiler overflowed its stack on Symfony's dev build).
#[test]
fn test_non_public_static_method_with_a_callable_parameter_compiles() {
    let out = compile_and_run(r##"<?php
class H {
    private static function wrap(callable $c) { return $c(); }
    protected static function both(?callable $c, int $n) { return ($c ?? [self::class, 'leaf'])() . $n; }
    private static function leaf() { return "leaf"; }
    public static function go(string $m, mixed ...$a) { return call_user_func_array([self::class, $m], $a); }
}
echo H::go('wrap', ['H', 'leaf']), "\n", H::go('both', null, 2), "\n", H::go('wrap', 'H::leaf'), "\n";
try { echo H::go('wrap', 'H::none'); } catch (TypeError $e) { echo explode(', called', $e->getMessage())[0], "\n"; }
"##);
    assert_eq!(out, r##"leaf
leaf2
leaf
H::wrap(): Argument #1 ($c) must be of type callable, string given
"##);
}
