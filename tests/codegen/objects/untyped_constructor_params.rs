//! Purpose:
//! Regression coverage for constructor parameters written without a type hint: they are
//! `mixed`, as in PHP, and every typed boundary they are forwarded to checks the value at run
//! time instead of refusing it at compile time (issue #2701).
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - A default does not type the parameter: `new C("text")` is valid for `$a = []`, so typing
//!   it `array` let a string reach code compiled for an array. The boundaries carry the proof:
//!   a typed parent constructor, a typed method or function, a typed property.
//! - Every expected value is verbatim `php` 8.6 stdout, including the `TypeError` text of the
//!   refused forwards.

use crate::support::*;

/// Verifies the issue's program: an untyped `$a = []` forwarded to a parent constructor that
/// declares `array $a`, called with a list, a string-keyed array and the default.
#[test]
fn test_untyped_defaulted_constructor_param_forwards_to_typed_parent_constructor() {
    let out = compile_and_run(
        r#"<?php
class P { public function __construct(array $a = [], int $f = 0) { echo count($a), ":", $f, "\n"; } }
class C extends P { public function __construct($a = [], int $f = 0) { parent::__construct($a, $f); } }
new C([1, 2]);
new C(["x" => 1, "y" => 2, "z" => 3], 7);
new C();
"#,
    );
    assert_eq!(out, "2:0\n3:7\n0:0\n");
}

/// Verifies the custom-exception shape: untyped `$message`, `$code` and `$previous = null`
/// forwarded to `Exception::__construct`, whose `$previous` is declared `?Throwable`.
#[test]
fn test_untyped_defaulted_constructor_params_forward_to_exception_constructor() {
    let out = compile_and_run(
        r#"<?php
class MyEx extends Exception {
    function __construct($message = "", $code = 0, $previous = null) {
        parent::__construct($message, $code, $previous);
    }
}
$e = new MyEx("boom", 3, new RuntimeException("inner"));
echo $e->getMessage(), " ", $e->getCode(), " ", $e->getPrevious()->getMessage(), "\n";
$e = new MyEx("solo");
echo $e->getMessage(), " ", $e->getCode(), " ", var_export($e->getPrevious(), true), "\n";
"#,
    );
    assert_eq!(out, "boom 3 inner\nsolo 0 NULL\n");
}

/// Verifies the same forward into a compiler-injected parent, `ArrayIterator`, whose
/// constructor takes the array in its raw storage: the box is checked, then unboxed.
#[test]
fn test_untyped_defaulted_constructor_param_forwards_to_builtin_array_parent() {
    let out = compile_and_run(
        r#"<?php
class K extends ArrayIterator {
    public function __construct($a = [], int $f = 0) { parent::__construct($a, $f); }
}
$k = new K([1, 2, 3]);
echo count($k), "\n";
foreach ($k as $i => $v) { echo "$i=$v\n"; }
"#,
    );
    assert_eq!(out, "3\n0=1\n1=2\n2=3\n");
}

/// Verifies the other `array` and class-typed boundaries a constructor body hands the
/// parameter to: a method, a static method, a function, typed properties and array builtins.
#[test]
fn test_untyped_defaulted_constructor_param_reaches_typed_boundaries_in_body() {
    let out = compile_and_run(
        r#"<?php
function takes(array $x) { echo "t", count($x), "\n"; }
class C {
    public function __construct($a = []) { $this->show($a); self::stat($a); }
    private function show(array $x) { echo implode(",", $x), "\n"; }
    private static function stat(array $x) { echo count($x), "\n"; }
}
class D {
    public array $items = [];
    public ?Throwable $prev = null;
    function __construct($items = [], $prev = null) {
        $this->items = $items;
        $this->prev = $prev;
        takes($items);
        sort($items);
        echo implode("-", $items), "\n";
        foreach ($items as $i) { echo $i; }
        echo "\n";
    }
}
new C([1, 2]);
$d = new D([3, 1, 2], new Exception("e"));
echo count($d->items), " ", $d->prev->getMessage(), "\n";
new D();
"#,
    );
    assert_eq!(out, "1,2\n2\nt3\n1-2-3\n123\n3 e\nt0\n\n\n");
}

/// Verifies a defaulted untyped parameter holds whatever the caller passes: the default
/// does not type it.
#[test]
fn test_untyped_defaulted_constructor_param_keeps_runtime_type_of_other_arguments() {
    let out = compile_and_run(
        r#"<?php
class C {
    function __construct($a = [], $n = 0, $s = "x", $z = null) {
        echo gettype($a), " ", gettype($n), " ", gettype($s), " ", gettype($z), "\n";
    }
}
new C();
new C("str", [1, 2], 3.5, new C());
new C(["k" => "v"], "7", null, false);
"#,
    );
    assert_eq!(
        out,
        "array integer string NULL\n\
         array integer string NULL\n\
         string array double object\n\
         array string NULL boolean\n"
    );
}

/// Verifies a method call on an untyped parameter is dispatched from the runtime class
/// instead of being typed from a placeholder.
#[test]
fn test_untyped_constructor_param_without_default_dispatches_at_runtime() {
    let out = compile_and_run(
        r#"<?php
class Tool { function name() { return "hammer"; } }
class Box {
    public $label;
    function __construct($tool) { $this->label = $tool->name(); }
}
$b = new Box(new Tool());
echo $b->label, "\n";
"#,
    );
    assert_eq!(out, "hammer\n");
}

/// Verifies a value that is not an array is refused when it is forwarded to the raw `array`
/// parameter of `ArrayIterator` or `ArrayObject`, with PHP's `TypeError` and no `called in`
/// suffix, instead of being read as an array header (it crashed while the default typed it).
#[test]
fn test_untyped_constructor_param_forwarded_to_builtin_array_parent_refuses_non_arrays() {
    let out = compile_and_run(
        r#"<?php
class K extends ArrayIterator {
    function __construct($a = []) { parent::__construct($a); echo "count=", $this->count(), "\n"; }
}
function mk(mixed $v): ArrayIterator { return new ArrayIterator($v); }
function mo(mixed $v): ArrayObject { return new ArrayObject($v); }
new K([1, 2, 3]);
new K(["a" => 1]);
new K();
foreach (["str", 7, null, 1.5, false] as $bad) {
    try { new K($bad); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
}
echo mk([4, 5])->count(), "\n";
try { mk("x"); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
echo count(mo(["k" => "v", "w" => "z"])), "\n";
try { mo(3); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
"#,
    );
    assert_eq!(out, r#"count=3
count=1
count=0
ArrayIterator::__construct(): Argument #1 ($array) must be of type array, string given
ArrayIterator::__construct(): Argument #1 ($array) must be of type array, int given
ArrayIterator::__construct(): Argument #1 ($array) must be of type array, null given
ArrayIterator::__construct(): Argument #1 ($array) must be of type array, float given
ArrayIterator::__construct(): Argument #1 ($array) must be of type array, false given
2
ArrayIterator::__construct(): Argument #1 ($array) must be of type array, string given
2
ArrayObject::__construct(): Argument #1 ($array) must be of type array, int given
"#);
}

/// Verifies a defaulted untyped parameter forwarded to declared `int` and `string` parameters
/// is checked like any `mixed` argument: numeric strings and ints convert, anything else
/// throws, where the default-derived type used to pass the box unchecked.
#[test]
fn test_untyped_defaulted_constructor_param_forwarded_to_scalar_parameters_is_checked() {
    let out = compile_and_run(
        r#"<?php
function take_int(int $n) { echo "int:$n\n"; }
function take_str(string $s) { echo "str:$s\n"; }
class C {
    function __construct($n = 0, $s = "") { take_int($n); take_str($s); }
}
function msg(TypeError $e): string { return explode(", called in", $e->getMessage())[0]; }
new C(4, "ok");
new C("4", 7);
new C();
try { new C("nope", [1]); } catch (TypeError $e) { echo msg($e), "\n"; }
try { new C(1, [1]); } catch (TypeError $e) { echo msg($e), "\n"; }
"#,
    );
    assert_eq!(out, r#"int:4
str:ok
int:4
str:7
int:0
str:
take_int(): Argument #1 ($n) must be of type int, string given
int:1
take_str(): Argument #1 ($s) must be of type string, array given
"#);
}

/// Verifies the custom-exception forward checks the `string` and `int` parameters of
/// `Exception::__construct` as PHP does: a numeric string and an integral float convert, an
/// array or a non-numeric string throws the internal `TypeError` (no `called in` suffix). The
/// subclass constructor used to switch the check off, for `new Exception(...)` as well.
#[test]
fn test_untyped_constructor_params_forwarded_to_exception_scalars_are_checked() {
    let out = compile_and_run(
        r#"<?php
class Plain extends Exception {}
class MyEx extends Exception {
    function __construct($message = "", $code = 0, $previous = null) {
        parent::__construct($message, $code, $previous);
    }
}
function box(mixed $v): mixed { return $v; }
$ok = new MyEx("m", "4");
echo $ok->getMessage(), ":", $ok->getCode(), "\n";
$ok = new MyEx(12, 4.0, new Plain("inner"));
echo $ok->getMessage(), ":", $ok->getCode(), ":", $ok->getPrevious()->getMessage(), "\n";
try { new MyEx([1], 0); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { new MyEx("m", "nope"); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { new MyEx("m", 1, new stdClass()); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { new Exception(box([1])); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { new Plain("m", box("nope")); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
"#,
    );
    assert_eq!(out, r#"m:4
12:4:inner
Exception::__construct(): Argument #1 ($message) must be of type string, array given
Exception::__construct(): Argument #2 ($code) must be of type int, string given
Exception::__construct(): Argument #3 ($previous) must be of type ?Throwable, stdClass given
Exception::__construct(): Argument #1 ($message) must be of type string, array given
Exception::__construct(): Argument #2 ($code) must be of type int, string given
"#);
}

/// Verifies the refused and the accepted forwards into internal constructors release every
/// box they own: the refused array check and scalar checks unwind without a leak.
#[test]
fn test_untyped_constructor_param_forwards_to_internal_parents_do_not_leak() {
    let output = compile_and_run_with_heap_debug(
        r#"<?php
function box(mixed $v): mixed { return $v; }
function make(int $i): array { return [$i, "s" . $i]; }
class K extends ArrayIterator {
    function __construct($a = []) { parent::__construct($a); }
}
class MyEx extends Exception {
    function __construct($message = "", $code = 0, $previous = null) {
        parent::__construct($message, $code, $previous);
    }
}
$n = 0; $c = 0;
for ($i = 0; $i < 300; $i++) {
    try { new K("s" . $i); } catch (TypeError $e) { $n++; }
    try { new ArrayIterator(box("t" . $i)); } catch (TypeError $e) { $n++; }
    try { new MyEx(make($i), 0); } catch (TypeError $e) { $n++; }
    try { new MyEx("m" . $i, "x" . $i); } catch (TypeError $e) { $n++; }
    $k = new K(make($i)); $c += $k->count();
    $it = new ArrayIterator(box(make($i))); $c += count($it);
    $e2 = new MyEx("m" . $i, "4"); $c += $e2->getCode();
}
echo $n, " ", $c, "\n";
"#,
    );
    assert!(output.success, "{}", output.stderr);
    assert_eq!(output.stdout, "1200 2400\n");
    assert!(output.stderr.contains("leak summary: clean"), "{}", output.stderr);
}

/// Verifies a `mixed` value of a wrong type bound to a builtin constructor's scalar parameter
/// throws php's `TypeError` on every binding form (direct, `parent::__construct`, named and
/// spread arguments) after every argument was evaluated, while null keeps php's deprecation
/// and the zero. The value used to be cast (`Array to string conversion`) with no error.
#[test]
fn test_mixed_arguments_to_builtin_constructor_scalar_parameters_are_checked() {
    let output = compile_and_run_with_heap_debug(
        r#"<?php
error_reporting(E_ALL & ~E_DEPRECATED);
function box(mixed $v): mixed { return $v; }
function side(): int { echo "side "; return 7; }
class E extends Exception { function __construct($m = "", $c = 0) { parent::__construct($m, $c); } }
function show(Closure $f): void {
    try { $f(); echo "none\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
}
show(fn() => new Exception(box([1])));
show(fn() => new E(box([1])));
show(fn() => new Exception(box(new stdClass()), side()));
show(fn() => new ErrorException("m", 1, box([2]), side() . ".php"));
show(fn() => new Exception(message: box([1]), code: side()));
show(fn() => new Exception(code: box("x"), message: "m"));
$args = [box([1]), 2];
show(fn() => new Exception(...$args));
$e = new Exception(box(null), box("5"));
echo var_export($e->getMessage(), true), " ", $e->getCode(), "\n";
$e = new E(box(12), box(null));
echo $e->getMessage(), " ", $e->getCode(), "\n";
"#,
    );
    assert!(output.success, "program failed: {}", output.stderr);
    assert_eq!(output.stdout, r#"Exception::__construct(): Argument #1 ($message) must be of type string, array given
Exception::__construct(): Argument #1 ($message) must be of type string, array given
side Exception::__construct(): Argument #1 ($message) must be of type string, stdClass given
side ErrorException::__construct(): Argument #3 ($severity) must be of type int, array given
side Exception::__construct(): Argument #1 ($message) must be of type string, array given
Exception::__construct(): Argument #2 ($code) must be of type int, string given
Exception::__construct(): Argument #1 ($message) must be of type string, array given
'' 5
12 0
"#);
    assert!(output.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", output.stderr);
}

/// Verifies the same refusal for the constructors lowered outside the ordinary internal-method
/// binding: the `ext/uri` classes and the Reflection owners, whose checker path skipped the
/// runtime check for a `mixed` name. The Reflection parameter is named `$property` by php and
/// `$property_name` here, a separate divergence the probe normalizes away.
#[test]
fn test_mixed_arguments_to_uri_and_reflection_constructors_are_checked() {
    let out = compile_and_run(
        r#"<?php
class A { public $x = 1; const Y = 2; }
function box(mixed $v): mixed { return $v; }
function show(Closure $f): void {
    try { echo $f(), "\n"; } catch (TypeError $e) { echo str_replace("_name)", ")", $e->getMessage()), "\n"; }
}
show(fn() => (new ReflectionProperty(A::class, box('x')))->getName());
show(fn() => (new ReflectionProperty(A::class, box([1])))->getName());
show(fn() => (new ReflectionClassConstant(A::class, box('Y')))->getValue());
show(fn() => (new ReflectionClassConstant(A::class, box([1])))->getValue());
show(fn() => (new Uri\Rfc3986\Uri(box('http://a.test/')))->getHost());
show(fn() => (new Uri\Rfc3986\Uri(box([1])))->getHost());
show(fn() => (new Uri\WhatWg\Url(box('http://b.test/')))->getAsciiHost());
show(fn() => (new Uri\WhatWg\Url(box([1])))->getAsciiHost());
"#,
    );
    assert_eq!(out, r#"x
ReflectionProperty::__construct(): Argument #2 ($property) must be of type string, array given
2
ReflectionClassConstant::__construct(): Argument #2 ($constant) must be of type string, array given
a.test
Uri\Rfc3986\Uri::__construct(): Argument #1 ($uri) must be of type string, array given
b.test
Uri\WhatWg\Url::__construct(): Argument #1 ($uri) must be of type string, array given
"#);
}

/// Verifies that under `strict_types=1` a `mixed` null bound to a builtin constructor's scalar
/// parameter is refused like any other wrong type: the coercive-mode deprecation and zero do
/// not apply.
#[test]
fn test_strict_types_mixed_null_to_builtin_constructor_scalar_parameters_is_refused() {
    let out = compile_and_run(
        r#"<?php
declare(strict_types=1);
function box(mixed $v): mixed { return $v; }
try { new Exception(box(null)); echo "none\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { new Exception("m", box(null)); echo "none\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
"#,
    );
    assert_eq!(out, r#"Exception::__construct(): Argument #1 ($message) must be of type string, null given
Exception::__construct(): Argument #2 ($code) must be of type int, null given
"#);
}
