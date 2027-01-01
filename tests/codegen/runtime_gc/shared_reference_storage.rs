//! Purpose:
//! Regression tests for storage shared by reference: properties, globals, closures, nullable scalar
//! parameters, hidden private slots and the values of inlined `eval` code.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime` through Rust's test harness.
//!
//! Key details:
//! - Every expected output is php 8.5's own, and every program must end with a clean heap.

use crate::support::compile_and_run_with_heap_debug;

/// Runs each fixture under the heap checker and compares its output with php's.
fn assert_cases(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        let out = compile_and_run_with_heap_debug(source);
        assert!(out.success, "program failed: {}\n{source}", out.stderr);
        assert_eq!(out.stdout, *expected, "{source}");
        assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}\n{source}", out.stderr);
    }
}

/// A place passed by reference from a loop is bound afresh on every turn and released with it.
#[test]
fn test_a_place_bound_by_reference_in_a_loop_is_rebound_each_turn() {
    assert_cases(&[
        (
            r####"<?php
class C { public int $n = 0; }
function w(int &$x): void { $x++; }
for ($i = 0; $i < 3; $i++) { $c = new C(); w($c->n); echo $c->n, "\n"; }"####,
            r####"1
1
1
"####,
        ),
        (
            r####"<?php
class C { public int $n = 0; }
function w(int &$x, mixed $v): void { $x = $v; }
for ($i = 0; $i < 3; $i++) { $c = new C(); w($c->n, 5); echo $c->n, "\n"; }"####,
            r####"5
5
5
"####,
        ),
        (
            r####"<?php
class C { public int $n = 0; }
function w(int &$x, mixed $v): void { $x = $v; }
for ($i = 0; $i < 3; $i++) { $c = new C(); w($c->n, "42"); echo $c->n, "\n"; }"####,
            r####"42
42
42
"####,
        ),
        (
            r####"<?php
class C { public int $n = 0; }
function w(int &$x): void { echo $x; }
for ($i = 0; $i < 3; $i++) { $c = new C(); try { w($c->n); } catch (TypeError $e) { echo $e->getMessage(); } echo $c->n, "\n"; }"####,
            r####"00
00
00
"####,
        ),
        (
            r####"<?php
class C { public int $n = 0; }
function w(int &$x): void { $x = 3; }
$c = new C(); w($c->n); echo $c->n; $c = new C(); w($c->n); echo $c->n;
function f() { for ($i = 0; $i < 3; $i++) { $c = new C(); w($c->n); echo $c->n, "\n"; } } f();"####,
            r####"333
3
3
"####,
        ),
        (
            r####"<?php
class C { public int $n = 0; public ?string $s = null; public array $a = []; public $u = 1; }
function w(int &$x, mixed $v): void { $x = $v; }
function ws(?string &$x, $v): void { $x = $v . "!"; }
function wm(mixed &$x, $v): void { $x = $v; }
function keep(mixed &$x): void { static $k = []; $k[] = &$x; }
function f() { $o = [];
for ($i = 0; $i < 4; $i++) { $c = new C(); $o[] = $c;
  foreach ([1, "5", "zz"] as $v) { try { w($c->n, $v); ws($c->s, $v); wm($c->u, $v); wm($c->n, $v); } catch (TypeError $e) { echo $e->getMessage(), "\n"; } echo $c->n, $c->s, $c->u, "\n"; }
  preg_match('/(\d)/', "a$i", $c->a); sort($c->a); echo implode(",", $c->a), "\n";
}
foreach ($o as $c) echo $c->n, $c->s, $c->u, count($c->a), "\n"; }
f();
for ($i = 0; $i < 3; $i++) { $c = new C(); keep($c->u); $c->u = $i; $l[] = $c; } foreach ($l as $c) echo $c->u;"####,
            r####"11!1
55!5
Cannot assign string to reference held by property C::$n of type int
55!5
0,0
11!1
55!5
Cannot assign string to reference held by property C::$n of type int
55!5
1,1
11!1
55!5
Cannot assign string to reference held by property C::$n of type int
55!5
2,2
11!1
55!5
Cannot assign string to reference held by property C::$n of type int
55!5
3,3
55!52
55!52
55!52
55!52
012"####,
        ),
    ]);
}

/// A boxed property slot holds null as a box, which pushing, nesting, returning and exporting read.
#[test]
fn test_null_reaches_a_boxed_property_slot_as_a_box() {
    assert_cases(&[
        (
            r####"<?php
class I { public $q = null; public mixed $m = null; public ?array $a = null; public ?I $i = null; public $z = [1]; }
function mk() { $o = new I; $o->z = null; $x = [$o->q, $o->m, $o->a, $o->i, $o->z, $GLOBALS['argc']]; $o->m = $o->q; $o->i = null; var_dump($o); return $x; }
for ($i = 0; $i < 2; $i++) { $x = mk(); var_export($x); echo json_encode($x), serialize($x); sort($x); print_r($x); var_dump(isset($x[0]), $x == [null], array_filter($x)); $c = clone new I; $c->q = $i; $c->q = null; var_export((array)$c); }"####,
            "object(I)#1 (5) {\n  [\"q\"]=>\n  NULL\n  [\"m\"]=>\n  NULL\n  [\"a\"]=>\n  NULL\n  [\"i\"]=>\n  NULL\n  [\"z\"]=>\n  NULL\n}\narray (\n  0 => NULL,\n  1 => NULL,\n  2 => NULL,\n  3 => NULL,\n  4 => NULL,\n  5 => 1,\n)[null,null,null,null,null,1]a:6:{i:0;N;i:1;N;i:2;N;i:3;N;i:4;N;i:5;i:1;}Array\n(\n    [0] => \n    [1] => \n    [2] => \n    [3] => \n    [4] => \n    [5] => 1\n)\nbool(false)\nbool(false)\narray(1) {\n  [5]=>\n  int(1)\n}\narray (\n  'q' => NULL,\n  'm' => NULL,\n  'a' => NULL,\n  'i' => NULL,\n  'z' => \n  array (\n    0 => 1,\n  ),\n)object(I)#1 (5) {\n  [\"q\"]=>\n  NULL\n  [\"m\"]=>\n  NULL\n  [\"a\"]=>\n  NULL\n  [\"i\"]=>\n  NULL\n  [\"z\"]=>\n  NULL\n}\narray (\n  0 => NULL,\n  1 => NULL,\n  2 => NULL,\n  3 => NULL,\n  4 => NULL,\n  5 => 1,\n)[null,null,null,null,null,1]a:6:{i:0;N;i:1;N;i:2;N;i:3;N;i:4;N;i:5;i:1;}Array\n(\n    [0] => \n    [1] => \n    [2] => \n    [3] => \n    [4] => \n    [5] => 1\n)\nbool(false)\nbool(false)\narray(1) {\n  [5]=>\n  int(1)\n}\narray (\n  'q' => NULL,\n  'm' => NULL,\n  'a' => NULL,\n  'i' => NULL,\n  'z' => \n  array (\n    0 => 1,\n  ),\n)",
        ),
    ]);
}

/// A function or class declared in a function or method body exists from the moment that body runs,
/// in an inlined `eval` too.
#[test]
fn test_functions_declared_inside_bodies_are_declared_when_they_run() {
    assert_cases(&[
        (
            r####"<?php
class T { public function __construct(public string $n) {} public function __destruct() { echo "destruct {$this->n}\n"; } }
function run(): void { eval('function echo_back($v) { return $v; }'); $local = new T('local'); $back = echo_back($local); echo "back is " . $back->n . "\n"; echo "scope end\n"; }
run(); echo "end\n";"####,
            r####"back is local
scope end
destruct local
end
"####,
        ),
        (
            r####"<?php
function q() { eval('class E3 { public $a = 5; } function eb3($v) { return $v; }'); echo (new E3)->a; $f = 'eb3'; echo function_exists('eb3'), $f(6);  echo \eb3(5); } q();"####,
            r####"5165"####,
        ),
        (
            r####"<?php
function q() { eval('function eb3($v) { return $v; }'); echo \eb3(5); } q();"####,
            r####"5"####,
        ),
        (
            r####"<?php
function q() { if (!function_exists('eb3')) { function eb3($v) { return $v; } } echo \eb3(5); $f = 'eb3'; echo $f(6), function_exists('eb3'); } q();
if ($argc > 0) { eval('function eb4($v) { return $v; }'); } echo eb4(7);"####,
            r####"5617"####,
        ),
        (
            r####"<?php
function q() { function eb3($v) { return $v; } echo eb3(5); } q();"####,
            r####"5"####,
        ),
        (
            r####"<?php
function q() { if (!function_exists('eb3')) { function eb3($v) { return $v; } } echo eb3(5); } q(); q();"####,
            r####"55"####,
        ),
        (
            r####"<?php
class Q { function m() { function eb3($v) { return $v; } } } echo function_exists('eb3') ? 1 : 0; (new Q)->m(); echo eb3(5);"####,
            r####"05"####,
        ),
    ]);
}

/// An argument refused for an object parameter is released once, and a caller may refuse again.
#[test]
fn test_a_refused_object_argument_is_released_once() {
    assert_cases(&[
        (
            r####"<?php
class Marker {}
class Sink { public function take(Marker $value): string { return "taken"; } }
class Provider { public function absent(): Marker|false { return false; } }
$sink = new Sink; $p = new Provider;
try { $sink->take($p->absent()); } catch (TypeError $e) { echo "ok\n"; }
try { $sink->take($p->absent()); } catch (TypeError $e) { echo "ok\n"; }
echo "end\n";"####,
            r####"ok
ok
end
"####,
        ),
    ]);
}

/// A property of a nullable or boxed receiver shares a variable by reference, and a rebind
/// publishes its new cell before the old value is destroyed.
#[test]
fn test_a_property_of_any_receiver_binds_by_reference() {
    assert_cases(&[
        (
            r####"<?php
class A { public ?int $v = 1; public ?int $w = 1; public $m; public $n; }
function f(?A $o, int $i) { if (!$o) return; $x = $i; $o->v =& $x; $o->w =& $x; $x = 9; echo $o->v, $o->w, "\n"; $y = $i; $o->m =& $y; $o->n =& $y; $y = 'q'; echo $o->m, $o->n, "\n"; $o->m = 5; echo $y, $o->n, "\n"; }
f(new A, $argc); f(null, 2);
$l = $argc ? new A : null; for ($i = 0; $i < 3; $i++) { $z = $i; $l->v =& $z; $l->w =& $z; $z++; echo $l->v, $l->w; }"####,
            r####"99
qq
55
112233"####,
        ),
        (
            r####"<?php
class A { public ?int $v = 1; public ?int $w = 1; public $m; public $n; }
function f(?A $o, int $i) { $x = $i; $b = new A; $b->v =& $x; try { $o->v =& $x; } catch (Error $e) { echo $e->getMessage(), $e->getLine(), "\n"; } $y = 1; try { $o->m =& $y; } catch (Error $e) { echo $e->getMessage(), $e->getLine(), "\n"; } $x = 4; echo $b->v, "\n"; }
f(null, 2); f(new A, 3);"####,
            r####"Attempt to modify property "v" on null3
Attempt to modify property "m" on null3
4
4
"####,
        ),
        (
            r####"<?php
class P { public ?H $h = null; public function __construct(public string $n) {} public function __destruct() { echo "~{$this->n} sees ", $this->h === null ? "?" : $this->h->o->n, "\n"; } }
class H { public ?P $o = null; }
function eight($argc) { $h = new H; $h->o = new P('old'); $h->o->h = $h; $y = new P('new' . $argc); $h->o =& $y; echo "bound ", $h->o->n, "\n"; }
eight($argc);"####,
            r####"~old sees new1
bound new1
~new1 sees ?
"####,
        ),
    ]);
}

/// A private property hidden by a subclass keeps its own storage shape when a reference widens one
/// of them.
#[test]
fn test_a_private_slot_hidden_by_a_subclass_keeps_its_own_storage() {
    assert_cases(&[
        (
            r####"<?php
class A { private $p = "old"; public function show(): void { var_dump($this->p); } }
class B extends A { public $p = 1; }
$b = new B(); $b->show(); $b->p = "7"; $b->show(); var_dump($b->p);
function bump(int &$s) { $s++; } bump($b->p); var_dump($b->p); $b->show();"####,
            r####"string(3) "old"
string(3) "old"
string(1) "7"
int(8)
string(3) "old"
"####,
        ),
        (
            r####"<?php
class A { private $p = "old"; public function show(): void { var_dump($this->p); } }
class B extends A { public $p = 1; }
function bump(int &$s) { $s++; } $b = new B(); $b->show(); bump($b->p); $b->show();"####,
            r####"string(3) "old"
string(3) "old"
"####,
        ),
        (
            r####"<?php
class A { private $p = "old"; public function show(): void { var_dump($this->p); } }
class B extends A { public $p = 1; }
function bump(&$s) { $s++; } $b = new B(); $b->show(); bump($b->p); $b->show();"####,
            r####"string(3) "old"
string(3) "old"
"####,
        ),
        (
            r####"<?php
class A { private $p = "old"; private $q = [1]; public function show(): void { var_dump($this->p, $this->q); } function up() { $r =& $this->q; $r[] = 2; } }
class B extends A { private $p = 1; function b() { bump($this->p); var_dump($this->p); } }
class C extends B { public $p = 2.5; public $q = 'c'; }
function bump(&$s) { $s++; } $b = new C(); $b->show(); $b->b(); bump($b->p); $b->up(); $b->show(); var_dump($b->p, $b->q); $b->p = 'z'; $b->show(); $b->b();
print_r($b); $c = clone $b; $c->b(); $b->b();"####,
            r####"string(3) "old"
array(1) {
  [0]=>
  int(1)
}
int(2)
string(3) "old"
array(2) {
  [0]=>
  int(1)
  [1]=>
  int(2)
}
float(3.5)
string(1) "c"
string(3) "old"
array(2) {
  [0]=>
  int(1)
  [1]=>
  int(2)
}
int(3)
C Object
(
    [p:A:private] => old
    [q:A:private] => Array
        (
            [0] => 1
            [1] => 2
        )

    [p:B:private] => 3
    [p] => z
    [q] => c
)
int(4)
int(4)
"####,
        ),
    ]);
}

/// A `?int &` or `?string &` parameter shares variables, properties and elements, converts like php
/// and never leaks the box of the cell.
#[test]
fn test_nullable_scalar_reference_parameters_share_their_source() {
    assert_cases(&[
        (
            r####"<?php
function f(?int &$r, $v) { $r = $v; return $r; }
$o = ['k' => 1]; f($o['k'], 4); echo $o['k'], "\n";"####,
            r####"4
"####,
        ),
        (
            r####"<?php
function f(?int &$r, int $v) { $r = $v; return $r; }
$o = ['k' => 1]; f($o['k'], 4); echo $o['k'], "\n";"####,
            r####"4
"####,
        ),
        (
            r####"<?php
function f(?int &$r, $v) { $r = $v; $r = $v + 1; $r++; return $r; }
$a = null; echo f($a, $argc), $a, "\n"; $o = ['k' => 1]; f($o['k'], 4); echo $o['k'], "\n"; class S { public static ?int $s = 1; } f(S::$s, 9); echo S::$s, "\n"; try { f($a, $argc ? 'zz' : 1); } catch (TypeError $e) { echo $e->getMessage(), "\n"; } echo $a;"####,
            r####"33
6
11
Unsupported operand types: string + int
zz"####,
        ),
        (
            r####"<?php
function f(?int &$r, int $v) { $r = $v; }
class P { public int $i = 1; public $u = 2; public array $a = [1, 2, 3]; } $p = new P; f($p->i, 5); echo $p->i; f($p->u, 6); echo $p->u; f($p->a[1], 7); echo implode(',', $p->a), "\n";
$m = [1, 2, 3]; f($m[1], 8); echo implode(',', $m), "\n";
$x = [[1, 2, 3]]; f($x[0][1], 9); echo implode(',', $x[0]), "\n"; $z = [1, 'a', 3]; f($z[0], 4); echo implode(',', $z), "\n";
$n = []; f($n[3], 4); var_dump($n); $i = 5; f($i, 3); echo $i; function gg(array &$a) { f($a[1], 2); f($a['q'], 2); return $a; } echo implode(',', gg($m));"####,
            r####"561,7,3
1,8,3
1,9,3
4,a,3
array(1) {
  [3]=>
  int(4)
}
31,2,3,2"####,
        ),
        (
            r####"<?php
function f(?int &$r, ?int $v) { $r = $v; }
$m = [1, 2, 3]; f($m[1], null); var_dump($m); $m = ['a' => 1, 'b' => 2]; f($m['a'], null); f($m['z'], null); var_dump($m);
function k(?bool &$b) { var_dump($b); $b = true; } $q = ['x' => false]; k($q['x']); k($q['y']['z']); var_dump($q);
class H { public static ?int $s = 1; public ?int $i = null; public array $a = []; } f(H::$s, 9); echo H::$s, "\n"; $h = new H; f($h->i, 4); f($h->a['n'], 5); var_dump($h);"####,
            r####"array(3) {
  [0]=>
  int(1)
  [1]=>
  NULL
  [2]=>
  int(3)
}
array(3) {
  ["a"]=>
  NULL
  ["b"]=>
  int(2)
  ["z"]=>
  NULL
}
bool(false)
NULL
array(2) {
  ["x"]=>
  bool(true)
  ["y"]=>
  array(1) {
    ["z"]=>
    bool(true)
  }
}
9
object(H)#1 (2) {
  ["i"]=>
  int(4)
  ["a"]=>
  array(1) {
    ["n"]=>
    int(5)
  }
}
"####,
        ),
        (
            r####"<?php
class N { public ?int $n = 1; public int $i = 2; public static ?int $s = 4; function f(?int &$r, $v) { $r = $v; } static function g(?int &$r) { $r = 7; } function t() { $this->f($this->n, 5); self::g($this->i); self::g(self::$s); } }
$n = new N; $n->t(); var_dump($n, N::$s); $n->f($n->n, null); var_dump($n->n);
try { $n->f($n->n, 'abc'); } catch (TypeError $e) { echo $e->getMessage(), "\n"; } try { $n->f($n->i, null); } catch (TypeError $e) { echo $e->getMessage(), "\n"; } var_dump($n->n, $n->i);
$fn = function (?int &$x) { $x = ($x ?? 0) + 1; }; $u = null; $fn($u); $fn($u); echo $u; $fn($n->n); echo $n->n; $t = 5; $fn($t); echo $t, "\n";
function rec(?int &$d, int $k) { if ($k) { $d++; rec($d, $k - 1); } } $d = null; rec($d, 4); echo $d; rec($undef, 2); var_dump($undef);
$q = [1, null]; array_walk($q, function (?int &$v) { $v = $v === null ? 9 : null; }); echo json_encode($q); call_user_func_array('rec', [&$d, 2]); echo $d;"####,
            r####"object(N)#1 (2) {
  ["n"]=>
  int(5)
  ["i"]=>
  int(7)
}
int(7)
NULL
Cannot assign string to reference held by property N::$n of type ?int
Cannot assign null to reference held by property N::$i of type int
NULL
int(7)
216
4int(2)
[null,9]6"####,
        ),
        (
            r####"<?php
function f(?int &$r, int $v) { $r = $v; } function g(int &$r, $v) { $r = $v; }
function h(mixed $m) { f($m, 3); return $m; } echo h(1), h(null);"####,
            r####"33"####,
        ),
        (
            r####"<?php
function g(int &$r, $v) { $r = $v; } function s(string &$r, $v) { $r = $v; }
$a = 1; g($a, $argc ? 'zz' : 1); var_dump($a); $b = 'a'; s($b, $argc ? [1] : 1); var_dump($b); $c = 'a'; s($c, null); var_dump($c);"####,
            r####"string(2) "zz"
array(1) {
  [0]=>
  int(1)
}
NULL
"####,
        ),
    ]);
}

/// A property whose declared type is stored boxed (`?string`, `?array`, a union, a nullable class)
/// gives up the value it held when it is passed by reference.
#[test]
fn test_typed_boxed_properties_passed_by_reference_release_their_old_value() {
    assert_cases(&[
        (
            r####"<?php class C { public ?string $s = null; public mixed $m = 1; public string|int $u = 2; public ?array $a = null; public ?C $c = null; } function w(mixed &$x) { $x = "abc"; } function f() { $c = new C(); w($c->m); echo $c->m; } f();"####,
            r####"abc"####,
        ),
        (
            r####"<?php class C { public ?string $s = null; public mixed $m = 1; public string|int $u = 2; public ?array $a = null; public ?C $c = null; } function w(string|int &$x) { $x = "abc"; } function f() { $c = new C(); w($c->u); echo $c->u; } f();"####,
            r####"abc"####,
        ),
        (
            r####"<?php class C { public ?string $s = null; public mixed $m = 1; public string|int $u = 2; public ?array $a = null; public ?C $c = null; } function w(?array &$x) { $x = [1]; } function f() { $c = new C(); w($c->a); echo count($c->a); } f();"####,
            r####"1"####,
        ),
        (
            r####"<?php class C { public ?string $s = null; public mixed $m = 1; public string|int $u = 2; public ?array $a = null; public ?C $c = null; } function w(?C &$x) { $x = new C; } function f() { $c = new C(); w($c->c); echo $c->c->u; } f();"####,
            r####"2"####,
        ),
        (
            r####"<?php class C { public ?string $s = null; public mixed $m = 1; public string|int $u = 2; public ?array $a = null; public ?C $c = null; } function w(&$x) { $x = "abc"; } function f() { $c = new C(); w($c->s); echo $c->s; } f();"####,
            r####"abc"####,
        ),
        (
            r####"<?php class C { public ?string $s = null; public mixed $m = 1; public string|int $u = 2; public ?array $a = null; public ?C $c = null; } function w(?string &$x) { } function f() { $c = new C(); w($c->s); echo $c->s; } f();"####,
            r####""####,
        ),
        (
            r####"<?php class C { public ?string $s = null; } function ws(?string &$x, $v): void { $x = $v . "!"; } function wt(?string &$x, $v): void { $x = $v; } function wn(?string &$x): void { $x = null; } function f() { $c = new C(); ws($c->s, 5); ws($c->s, 6); echo $c->s; } f();"####,
            r####"6!"####,
        ),
    ]);
}

/// The value of a literal `eval` belongs to its reader: a discarded object is destroyed on the
/// spot.
#[test]
fn test_the_value_of_an_inlined_eval_is_released_at_its_read() {
    assert_cases(&[
        (
            r####"<?php
class B { public $name = 'n'; function __destruct() { echo "d{$this->name}\n"; } }
$x = eval('return new B();');
unset($x);
echo "end\n";"####,
            r####"dn
end
"####,
        ),
        (
            r####"<?php
class B { public $name = 'n'; function __destruct() { echo "d{$this->name}\n"; } }
function d(B $b) { return $b->name; }
$x = eval('return new B();'); echo d($x), "\n"; unset($x); echo "a\n";
for ($i = 0; $i < 2; $i++) { $c = eval('return new B();'); $c->name = "c$i"; } echo "b\n"; $c = null; echo "end\n";"####,
            r####"n
dn
a
dc0
b
dc1
end
"####,
        ),
    ]);
}

/// A superglobal or a `global` variable bound to a property shares one cell, which the object
/// releases.
#[test]
fn test_superglobals_and_globals_bound_to_properties_share_one_cell() {
    assert_cases(&[
        (
            r####"<?php
class W { protected $s; function __construct() { $this->s = &$_SERVER; } }
$p = new W(); unset($p); echo 1;"####,
            r####"1"####,
        ),
        (
            r####"<?php
class W { public $s; function f() { $this->s = &$_GET; } }
$_GET['a'] = 'b'; $p = new W(); $p->f(); echo count($p->s); unset($p); echo 1;"####,
            r####"11"####,
        ),
        (
            r####"<?php
class W { public $s; function f() { $a = ['x' => str_repeat('a', 3)]; $this->s = &$a; } function g() { global $z; $this->s = &$z; } }
$z = ['a' => str_repeat('b', 3)]; $p = new W(); $p->f(); echo count($p->s); $p->g(); echo count($p->s); unset($p); echo 1;"####,
            r####"111"####,
        ),
        (
            r####"<?php
class W { public $s; function g() { global $z; $this->s = &$z; } }
$z = ['a' => str_repeat('b', 3)]; $p = new W(); $p->g(); echo count($p->s); $p->s['q'] = 1; echo count($z); unset($p); echo 1;"####,
            r####"121"####,
        ),
        (
            r####"<?php class P { public $a; public array $b = []; function t() { global $z, $n; $this->a = &$z; $this->a["o"] = 1; } function u() { global $z; $this->b = &$z; } function v() { global $z, $n; $this->a = &$z; $n = [str_repeat("x", 2)]; $this->a = &$n; } } $z = ["a" => str_repeat("b", 3)]; $p = new P; $p->t(); echo count($z); unset($p);"####,
            r####"2"####,
        ),
        (
            r####"<?php class P { public $a; public array $b = []; function t() { global $z, $n; $this->a = &$z; $this->a["o"] = 1; } function u() { global $z; $this->b = &$z; } function v() { global $z, $n; $this->a = &$z; $n = [str_repeat("x", 2)]; $this->a = &$n; } } $z = ["a" => str_repeat("b", 3)]; $p = new P; $p->v(); $q = clone $p; $q->a[] = 2; echo count($n); unset($p, $q);"####,
            r####"2"####,
        ),
    ]);
}

/// A property, a closure and a by-reference result keep the cell of a global alive after the global
/// is unset.
#[test]
fn test_references_to_a_global_outlive_its_unset() {
    assert_cases(&[
        (
            r####"<?php
function mk() { global $z; return function () use (&$z) { $z['n'] = ($z['n'] ?? 0) + 1; return count($z); }; }
function &rf() { global $z; return $z; }
$z = ['a' => str_repeat('b', 3)]; $f = mk(); echo $f(), $f(); $f = null; $r = &rf(); $r['k'] = str_repeat('v', 2); echo count($z); unset($r);
class P { public $a; public array $b = []; function t() { global $z, $n; $this->a = &$z; $this->a['o'] = 1; $this->b = &$z; $n = [str_repeat('x', 2)]; $this->a = &$n; } }
$p = new P; $p->t(); echo count($z), count($p->a), count($p->b); $q = clone $p; $q->a[] = 2; echo count($n); unset($p, $q); $s = serialize([&$z]); echo strlen($s);
foreach ([1, 2] as $i) { $o = new P; $o->t(); } unset($o); echo count($z), "\n";"####,
            r####"2234142754
"####,
        ),
        (
            r####"<?php
function mk() { global $z; return function () use (&$z) { $z[] = str_repeat('q', 2); return count($z); }; }
$z = [str_repeat('b', 3)]; $f = mk(); echo $f();
unset($GLOBALS['z']); $pad = []; for ($i = 0; $i < 20; $i++) { $pad[] = str_repeat('p', $i + 1); }
echo $f(), $f(); var_dump(isset($GLOBALS['z']));
$g2 = Closure::bind($f, null); echo $g2(); $f = null; echo $g2(); $g2 = null;
class T { public array $b = []; public ?string $s = null; }
function tb(T $t) { global $y, $w; $t->b = &$y; $t->s = &$w; }
$y = [str_repeat('c', 3)]; $w = str_repeat('w', 4); $t = new T; tb($t);
unset($GLOBALS['y'], $GLOBALS['w']); $pad = []; for ($i = 0; $i < 20; $i++) { $pad[] = str_repeat('p', $i + 1); }
$t->b[] = 2; echo count($t->b), $t->s, $t->b[0]; $t = null; $pad = null; echo "\n";"####,
            r####"234bool(false)
562wwwwccc
"####,
        ),
        (
            r####"<?php function &rf() { global $z; return $z; } $z = ["a" => str_repeat("b", 3)]; $r = &rf(); $r['k'] = str_repeat('v', 2); echo count($z); unset($r);"####,
            r####"2"####,
        ),
    ]);
}

/// `Closure::bind`, `bindTo` and `call` leave the closure they start from with its own single
/// owner.
#[test]
fn test_a_bound_closure_releases_the_closure_it_was_made_from() {
    assert_cases(&[
        (
            r####"<?php
class V { public $n = 3; function m() { return 4; } }
function mk() { return function () { return isset($this) ? $this->n : 5; }; }
function a() { $f = mk(); echo $f->call(new V); $f = null; }
function b() { $f = mk(); $g = $f->bindTo(new V, V::class); $f = null; echo $g(); $g = null; }
function c($n) { $f = $n ? mk() : null; $g = Closure::bind($f, new V); $f = 'x'; echo $g(); }
function d() { $f = mk(); $f = Closure::bind($f, new V); echo $f(); $f = null; }
function e() { $f = [mk()]; $g = Closure::bind($f[0], new V); $f = null; echo $g(); }
for ($i = 0; $i < 2; $i++) { a(); b(); c($argc); d(); e(); }"####,
            r####"3333333333"####,
        ),
        (
            r####"<?php function mk() { return function () { return 5; }; } $f = mk(); $g2 = Closure::bind($f, null); $f = null; $g2 = null; echo 1;"####,
            r####"1"####,
        ),
        (
            r####"<?php function mk() { return function () { return 5; }; } function t() { $f = mk(); $g2 = Closure::bind($f, null); $f = null; echo $g2(); } t(); t();"####,
            r####"55"####,
        ),
    ]);
}

/// A variable that held something else calls the method closure assigned to it, with named, spread
/// and by-reference arguments.
#[test]
fn test_a_boxed_variable_calls_a_method_closure() {
    assert_cases(&[
        (
            r####"<?php class V { public $n = 3; function m() { return 4; } } function mk() { return function () { return isset($this) ? $this->n : 5; }; } $f = mk(); $f = null; $f = (new V)->m(...); echo $f();"####,
            r####"4"####,
        ),
        (
            r####"<?php
class V { public $n = 3; function m(int $a = 1, &$r = null) { $r = $a + 1; return $a . 's'; } function v(...$x) { return count($x) . implode(',', array_keys($x)); } function __invoke($q) { return $q * 2; } }
function mk() { return function () { return 5; }; }
$f = mk(); echo $f(); $f = null; $f = (new V)->m(...); echo $f(), $f(7), $f(a: 9); $k = 0; $f(4, $k); echo $k;
$f = 3; $f = (new V)->v(...); echo $f(1, 2, z: 3), $f(...['a' => 1]);
function t($n) { $f = $n; echo $f; $f = (new V)->m(...); echo $f(6); $f = new V; echo $f(4); $f = [new V, 'm']; echo $f(8); $f = null; try { $f = (new V)->m(...); $f('zz'); } catch (TypeError $e) { echo substr($e->getMessage(), 0, 50); } }
t(1); t(2); echo "\n";"####,
            r####"51s7s9s530,1,z1a16s88sV::m(): Argument #1 ($a) must be of type int, stri26s88sV::m(): Argument #1 ($a) must be of type int, stri
"####,
        ),
    ]);
}

/// In a program holding operator classes, `++` and `--` of a boxed property or element keep php's
/// string, null and float rules.
#[test]
fn test_boxed_increments_follow_php_next_to_operator_classes() {
    assert_cases(&[
        (
            r####"<?php
error_reporting(0); $op = new BcMath\Number('1'); echo $op + 1, "\n";
class Bag { private array $d = []; public $raw; function __get($n): mixed { return $this->d[$n]; } function __set($n, $v) { $this->d[$n] = $v; } }
function seed($n) { return $n === 0 ? 'a' : ($n === 1 ? '5' : ($n === 2 ? 1.5 : ($n === 3 ? null : 7))); }
for ($i = 0; $i < 5; $i++) { $x = new Bag; $x->c = seed($i); $x->c++; var_dump($x->c); ++$x->c; var_dump($x->c); var_dump($x->c++); $x->raw = seed($i); $x->raw++; var_dump($x->raw); $a = ['k' => seed($i), 1 => 'z']; $a['k']++; ++$a['k']; var_dump($a['k']); }
$x = new Bag; $x->c = new BcMath\Number('4'); $x->c++; echo $x->c, "\n"; $x->c = seed(4); $x->c--; var_dump($x->c); $x->c = seed(3); $x->c--; var_dump($x->c); $x->c = seed(1); $x->c--; var_dump($x->c);"####,
            r####"2
string(1) "b"
string(1) "c"
string(1) "c"
string(1) "b"
string(1) "c"
int(6)
int(7)
int(7)
int(6)
int(7)
float(2.5)
float(3.5)
float(3.5)
float(2.5)
float(3.5)
int(1)
int(2)
int(2)
int(1)
int(2)
int(8)
int(9)
int(9)
int(8)
int(9)
5
int(6)
NULL
int(4)
"####,
        ),
    ]);
}

/// `++` and `--` leave a boolean as it is, and the box the warning is made from is released.
#[test]
fn test_steps_on_booleans_release_the_box_they_warn_with() {
    assert_cases(&[
        (
            r####"<?php error_reporting(0); class M { public bool $p; } function one($argc) { $m = new M; $m->p = $argc; $x =& $m->p; $x = $argc + 2; $x++; var_dump($m->p); } one($argc);"####,
            r####"bool(true)
"####,
        ),
        (
            r####"<?php error_reporting(0); function one($n) { $b = $n > 0; for ($i = 0; $i < 3; $i++) { $b++; --$b; } var_dump($b); $o = new stdClass; $o->b = $b; $o->b++; var_dump($o->b); $a = [$b, 1 => false]; $a[0]++; $a[1]--; var_dump($a); } one($argc); class T { public bool $q = true; public static bool $s = false; public ?bool $n = null; } $t = new T; $t->q++; T::$s--; $t->n--; $t->n = true; ++$t->n; var_dump($t->q, T::$s, $t->n); $r =& $t->q; $r++; $r--; var_dump($t->q);"####,
            r####"bool(true)
bool(true)
array(2) {
  [0]=>
  bool(true)
  [1]=>
  bool(false)
}
bool(true)
bool(false)
bool(true)
bool(true)
"####,
        ),
        (
            r####"<?php class M { public ?int $p; public int $i = 1; public float $f = 1.5; } function one() { $m = new M; $m->p = 1; $x =& $m->p; $x++; $y =& $m->i; $y++; ++$y; $z =& $m->f; $z++; $z--; var_dump($m); } one();"####,
            r####"object(M)#1 (3) {
  ["p"]=>
  &int(2)
  ["i"]=>
  &int(3)
  ["f"]=>
  &float(1.5)
}
"####,
        ),
        (
            r####"<?php
class OrderedHashMapIterator implements \Iterator
{
    private int $cursor = 0;
    private int $cursorId;
    private ?string $key = null;
    /** @var TValue|null */
    private mixed $current = null;

    /**
     * @param TValue[]        $elements       The elements of the map, indexed by their
     *                                        keys
     * @param list<string>    $orderedKeys    The keys of the map in the order in which
     *                                        they should be iterated
     * @param array<int, int> $managedCursors An array from which to reference the
     *                                        iterator's cursor as long as it is alive.
     *                                        This array is managed by the corresponding
     *                                        {@link OrderedHashMap} instance to support
     *                                        recognizing the deletion of elements.
     */
    public function __construct(
        private array &$elements,
        private array &$orderedKeys,
        private array &$managedCursors,
    ) {
        $this->cursorId = \count($managedCursors);

        $this->managedCursors[$this->cursorId] = &$this->cursor;
    }

    public function __serialize(): array
    {
        throw new \BadMethodCallException('Cannot serialize '.__CLASS__);
    }

    public function __unserialize(array $data): void
    {
        throw new \BadMethodCallException('Cannot unserialize '.__CLASS__);
    }

    /**
     * Removes the iterator's cursors from the managed cursors of the
     * corresponding {@link OrderedHashMap} instance.
     */
    public function __destruct()
    {
        // Use array_splice() instead of unset() to prevent holes in the
        // array indices, which would break the initialization of $cursorId
        array_splice($this->managedCursors, $this->cursorId, 1);
    }

    public function current(): mixed
    {
        return $this->current;
    }

    public function next(): void
    {
        ++$this->cursor;

        if (isset($this->orderedKeys[$this->cursor])) {
            $this->key = $this->orderedKeys[$this->cursor];
            $this->current = $this->elements[$this->key];
        } else {
            $this->key = null;
            $this->current = null;
        }
    }

    public function key(): mixed
    {
        return $this->key;
    }

    public function valid(): bool
    {
        return null !== $this->key;
    }

    public function rewind(): void
    {
        $this->cursor = 0;

        if (isset($this->orderedKeys[0])) {
            $this->key = $this->orderedKeys[0];
            $this->current = $this->elements[$this->key];
        } else {
            $this->key = null;
            $this->current = null;
        }
    }
}
class OrderedHashMap implements \ArrayAccess, \IteratorAggregate, \Countable
{
    /**
     * The keys of the map in the order in which they were inserted or changed.
     *
     * @var list<string>
     */
    private array $orderedKeys = [];

    /**
     * References to the cursors of all open iterators.
     *
     * @var array<int, int>
     */
    private array $managedCursors = [];

    /**
     * Creates a new map.
     *
     * @param TValue[] $elements The initial elements of the map, indexed by their keys
     */
    public function __construct(
        private array $elements = [],
    ) {
        // the explicit string type-cast is necessary as digit-only keys would be returned as integers otherwise
        $this->orderedKeys = array_map(strval(...), array_keys($elements));
    }

    public function offsetExists(mixed $key): bool
    {
        return isset($this->elements[$key]);
    }

    public function offsetGet(mixed $key): mixed
    {
        if (!isset($this->elements[$key])) {
            throw new \OutOfBoundsException(\sprintf('The offset "%s" does not exist.', $key));
        }

        return $this->elements[$key];
    }

    public function offsetSet(mixed $key, mixed $value): void
    {
        if (null === $key) {
            $this->elements[] = $value;
            $key = array_key_last($this->elements);
            $this->orderedKeys[] = (string) $key;
        } elseif (!\array_key_exists($key, $this->elements)) {
            $this->orderedKeys[] = (string) $key;
        }

        $this->elements[$key] = $value;
    }

    public function offsetUnset(mixed $key): void
    {
        if (false !== ($position = array_search((string) $key, $this->orderedKeys))) {
            array_splice($this->orderedKeys, $position, 1);
            unset($this->elements[$key]);

            foreach ($this->managedCursors as $i => $cursor) {
                if ($cursor >= $position) {
                    --$this->managedCursors[$i];
                }
            }
        }
    }

    public function getIterator(): \Traversable
    {
        return new OrderedHashMapIterator($this->elements, $this->orderedKeys, $this->managedCursors);
    }

    public function count(): int
    {
        return \count($this->elements);
    }
}
interface FI extends \ArrayAccess, \Traversable, \Countable { function getName(): string; }
class F implements \IteratorAggregate, FI { private OrderedHashMap $children; function __construct(private string $n) { $this->children = new OrderedHashMap(); }
 function getName(): string { return $this->n; } function getIterator(): \Traversable { return $this->children; } function count(): int { return count($this->children); }
 function offsetExists(mixed $k): bool { return isset($this->children[$k]); } function offsetGet(mixed $k): mixed { return $this->children[$k]; } function offsetSet(mixed $k, mixed $v): void { $this->children[$k] = $v; } function offsetUnset(mixed $k): void { unset($this->children[$k]); } }
$f = new F('root'); $f['content'] = 5; $f['b'] = 6; foreach ($f as $k => $c) echo $k, $c;"####,
            r####"content5b6"####,
        ),
    ]);
}

/// A by-reference method returns the cell of a property that a `?int &` parameter elsewhere made
/// boxed, through its whole class family.
#[test]
fn test_a_reference_result_shares_the_boxed_storage_of_its_property() {
    assert_cases(&[
        (
            r####"<?php
class Proxy { private ?int $usageIndex; private ?Closure $r; function __construct(private array &$data, ?int &$usageIndex, ?callable $r) { $this->usageIndex = &$usageIndex; $this->r = $r === null ? null : $r(...); } function bag() { ++$this->usageIndex; return $this; } function isEmpty(): bool { if (!isset($this->data['k'])) { return true; } ++$this->usageIndex; return false; } }
class S { private array $data = []; private int $usageIndex = 0; public $p; function reg() { $this->p = new Proxy($this->data, $this->usageIndex, null); } public function &getUsageIndex(): int { return $this->usageIndex; } function bump() { $this->usageIndex++; } }
$s = new S; $s->reg(); echo $s->getUsageIndex(); $s->p->bag(); echo $s->getUsageIndex(); $s->bump(); echo $s->getUsageIndex();
$u = $s->getUsageIndex(); $i = &$s->getUsageIndex(); $i = 9; echo $s->getUsageIndex(), $u; $s->p->bag(); var_dump($i, $s->getUsageIndex()); $s->p->isEmpty(); var_dump($i === $s->getUsageIndex());
$q = new S; $j = &$q->getUsageIndex(); $j += 5; var_dump($q->getUsageIndex());"####,
            r####"01292int(10)
int(10)
bool(true)
int(5)
"####,
        ),
        (
            r####"<?php
interface I { function &idx(): int; } abstract class B implements I { protected int $n = 1; function &idx(): int { return $this->n; } }
class K extends B { private int $own = 40; function &idx(): int { return $this->own; } function link() { w($this->n); } } class L implements I { public int $z = 7; function &idx(): int { $l = 3; return $l; } } class M extends B {}
function w(?int &$x) { $x = ($x ?? 0) + 1; }
function bump(I $o) { $r = &$o->idx(); $r++; echo $o->idx(), " "; if ($o instanceof K) { $o->link(); } try { $r = $GLOBALS['argc'] > 5 ? 1 : "zz"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
bump(new K); bump(new M); bump(new L);
echo (new ReflectionMethod('K', 'idx'))->getReturnType(), "\n"; $c = [new K, 'idx']; echo $c(), call_user_func($c), "\n";"####,
            r####"41 Cannot assign string to reference held by property K::$own of type int
2 Cannot assign string to reference held by property B::$n of type int
3 int
4040
"####,
        ),
        (
            r####"<?php
class Q { public int $q = 5; public ?string $s = null; private float $f = 1.5; function &f(): mixed { return $this->f; } }
function &slot(Q $q): mixed { return $q->q; } function &str(Q $q): mixed { return $q->s; }
$q = new Q; $y = &slot($q); $y = 12; $y++; echo $q->q, gettype($q->q), "\n";
try { $y = "zz"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } $y = "7"; var_dump($q->q);
$s = &str($q); $s = "abc"; $s .= "d"; var_dump($q->s); $s = null; var_dump($q->s); $f = &$q->f(); $f = 3; var_dump($q);"####,
            r####"13integer
Cannot assign string to reference held by property Q::$q of type int
int(7)
string(4) "abcd"
NULL
object(Q)#1 (3) {
  ["q"]=>
  &int(7)
  ["s"]=>
  &NULL
  ["f":"Q":private]=>
  &float(3)
}
"####,
        ),
    ]);
}
