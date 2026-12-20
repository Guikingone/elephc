//! Purpose:
//! Regression coverage for dynamic first-class callable syntax (issue 828).
//!
//! Called from:
//! - The codegen integration test suite.
//!
//! Key details:
//! - Exercises callable conversion, capture lifetime, and single evaluation.

use crate::support::*;

/// The issue's wrapper returns a Closure that preserves its captured environment.
#[test]
fn test_issue_828_dynamic_first_class_callable_wrapper() {
    let out = compile_and_run(r#"<?php
function wrap(callable $method): Closure { return $method(...); }
$prefix = "hello ";
$original = function(string $name) use ($prefix): string { return $prefix . $name; };
$wrapped = wrap($original);
unset($original);
echo get_class($wrapped), "|", $wrapped("Ada"), "|";
$builtin = "strtoupper";
$upper = $builtin(...);
echo $upper("ok");
"#);
    assert_eq!(out, "Closure|hello Ada|OK");
}

/// Postfix and grouped expressions evaluate once before the resulting closure is called.
#[test]
fn test_issue_828_dynamic_first_class_callable_expressions() {
    let out = compile_and_run(r#"<?php
namespace Issue828;
class Closure {}
function factory(): callable {
    echo "created|";
    return fn(int $n): int => $n + 2;
}
$created = factory()(...);
echo $created(3), "|";
$callbacks = [fn(int $n): int => $n * 2];
$element = $callbacks[0](...);
echo $element(4), "|";
$grouped = ($created)(...);
echo $grouped(5), "|", get_class($grouped);
"#);
    assert_eq!(out, "created|5|8|7|Closure");
}

/// Conversion preserves bound receivers and reference parameter writeback.
#[test]
fn test_issue_828_dynamic_first_class_callable_receiver_and_reference() {
    let out = compile_and_run(r#"<?php
class Counter828 {
    public int $offset = 4;
    public function add(int &$value): int { $value += $this->offset; return $value; }
}
$object = new Counter828();
$callback = [$object, "add"];
$closure = $callback(...);
unset($callback);
unset($object);
$value = 3;
echo $closure($value), "|", $value;
"#);
    assert_eq!(out, "7|7");
}

/// Names discovered at runtime keep otherwise unreachable functions and methods alive.
#[test]
fn test_issue_828_dynamic_first_class_callable_reachability() {
    let out = compile_and_run(r#"<?php
function hidden828(): string { return "function|"; }
function pick828(): string { return "hidden828"; }
$name = $argc > 0 ? "hidden828" : "hidden828";
$function = $name(...);
echo $function();
$factory = pick828()(...);
echo $factory();
class Hidden828 {
    public function ping(): string { return "method"; }
    public function pong(): string { return "other"; }
}
$box = new Hidden828();
$method = $argc > 1 ? "pong" : "ping";
$callback = [$box, $method];
$closure = $callback(...);
echo $closure();
"#);
    assert_eq!(out, "function|function|method");
}

/// Invalid targets throw Error for syntax and TypeError for the explicit PHP factory.
#[test]
fn test_issue_828_dynamic_first_class_callable_errors() {
    let out = compile_and_run(r#"<?php
$name = "missing_callable_828";
try { $f = $name(...); } catch (Error $e) { echo get_class($e), "|"; }
$number = 1;
try { $f = $number(...); } catch (Error $e) { echo get_class($e), "|"; }
$invalid = $argc > 0 ? 1 : "missing_callable_828";
try { $f = $invalid(...); } catch (Error $e) { echo get_class($e), "|"; }
try { $f = Closure::fromCallable($name); } catch (TypeError $e) { echo get_class($e); }
$short = ["strtoupper"];
try { $f = $short(...); } catch (Error $e) { echo "|short"; }
$extra = ["Missing828", "m", "extra"];
try { $f = $extra(...); } catch (Error $e) { echo "|extra"; }
$keys = [0 => "Missing828", 2 => "m"];
try { $f = $keys(...); } catch (Error $e) { echo "|keys"; }
"#);
    assert_eq!(out, "Error|Error|Error|TypeError|short|extra|keys");
}

/// All callable storage shapes preserve runtime receivers and key-based array selectors.
#[test]
fn test_issue_828_dynamic_first_class_callable_storage_shapes() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class Parent828 {}
class Child828 extends Parent828 {
    public function __invoke(): string { return "invoke|"; }
    public function read(): string { return "array|"; }
}
function objectWrap828(object $value): Closure { return $value(...); }
function parentWrap828(Parent828 $value): Closure { return $value(...); }
function iterableWrap828(iterable $value): Closure { return $value(...); }
$object = new Child828();
$assoc = [1 => "read", 0 => $object];
$closure = $assoc(...);
echo $closure();
$iterable = iterableWrap828($assoc);
echo $iterable();
$generic = objectWrap828($object);
echo $generic();
$parent = parentWrap828($object);
echo $parent();
$plain = new Parent828();
try { $invalid = $plain(...); } catch (Error $e) { echo get_class($e); }
"#);
    assert_eq!(out.stdout, "array|array|invoke|invoke|Error", "{}", out.stderr);
    assert!(out.success, "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The explicit factory shares named and unpacked argument planning with ordinary calls.
#[test]
fn test_issue_828_dynamic_first_class_callable_factory_arguments() {
    let out = compile_and_run(r#"<?php
$name = "strtoupper";
$spread = Closure::fromCallable(...[$name]);
echo $spread("ok"), "|";
$named = Closure::fromCallable(callback: $name);
echo $named("yes");
"#);
    assert_eq!(out, "OK|YES");
}

/// Factory descriptors retain lexical access after escaping and deny outside conversions.
#[test]
fn test_issue_828_dynamic_first_class_callable_lexical_scope() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class Scoped828 {
    private function secret(): string { return "private|"; }
    protected function inherited(): string { return "protected|"; }
    private static function hiddenStatic(): string { return "static|"; }
    public function make(): Closure {
        $callback = [$this, "secret"];
        return $callback(...);
    }
    public function factory(): Closure {
        $callback = [$this, "secret"];
        return Closure::fromCallable($callback);
    }
    public static function makeStatic(): Closure {
        $callback = self::class . "::hiddenStatic";
        return $callback(...);
    }
    public static function makeStaticArray(string $class): Closure {
        $callback = [$class, "hiddenStatic"];
        return $callback(...);
    }
    public static function makeStaticString(string $class): Closure {
        $callback = $class . "::hiddenStatic";
        return Closure::fromCallable($callback);
    }
}
class ScopedChild828 extends Scoped828 {
    private function secret(): string { return "child|"; }
    public function makeProtected(): Closure {
        $callback = [1 => "inherited", 0 => $this];
        return $callback(...);
    }
}
class ScopedStaticShadow828 extends Scoped828 {
    private static function hiddenStatic(): string { return "shadow|"; }
}
class ScopedStaticGrandchild828 extends ScopedStaticShadow828 {}
class ProtectedRoot828 {
    protected function f(): string { return "root|"; }
    protected static function g(): string { return "root|"; }
}
class ProtectedLeft828 extends ProtectedRoot828 {
    public function make(object $object): Closure {
        $callback = [$object, "f"];
        return $callback(...);
    }
    public static function makeStatic(string $class): Closure {
        $callback = [$class, "g"];
        return Closure::fromCallable($callback);
    }
}
class ProtectedRight828 extends ProtectedRoot828 {
    protected function f(): string { return "right|"; }
    protected static function g(): string { return "right|"; }
}
class ProtectedGrandchild828 extends ProtectedRight828 {}
$object = new Scoped828();
$child = new ScopedChild828();
$first = $object->make();
$second = $object->factory();
$third = Scoped828::makeStatic();
$fourth = $child->makeProtected();
$fifth = $child->make();
echo $first(), $second(), $third(), $fourth(), $fifth();
$sixth = Scoped828::makeStaticArray(ScopedChild828::class);
$seventh = Scoped828::makeStaticString(ScopedChild828::class);
echo $sixth(), $seventh();
$left = new ProtectedLeft828();
$sibling = $left->make(new ProtectedRight828());
$descendant = $left->make(new ProtectedGrandchild828());
$siblingStatic = ProtectedLeft828::makeStatic(ProtectedRight828::class);
$descendantStatic = ProtectedLeft828::makeStatic(ProtectedGrandchild828::class);
echo $sibling(), $descendant(), $siblingStatic(), $descendantStatic();
try { $bad = Scoped828::makeStaticArray(ScopedStaticShadow828::class); } catch (Error $e) { echo "shadow|"; }
try { $bad = Scoped828::makeStaticString(ScopedStaticGrandchild828::class); } catch (TypeError $e) { echo "grandchild|"; }
$outside = [$object, "secret"];
try { $bad = $outside(...); } catch (Error $e) { echo get_class($e), "|"; }
try { $bad = Closure::fromCallable($outside); } catch (TypeError $e) { echo get_class($e); }
"#);
    assert_eq!(out.stdout, "private|private|static|protected|private|static|static|right|right|right|right|shadow|grandchild|Error|TypeError", "{}", out.stderr);
    assert!(out.success, "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// `$object->$method(...)` binds the receiver and resolves the method where it is written:
/// visibility is the creation scope's, `__call` answers a method the scope cannot reach, a static
/// method converts too, and the receiver expression runs once however often the result is called.
#[test]
fn test_dynamic_method_first_class_callable_binds_at_creation() {
    let out = compile_and_run(r#"<?php
class A {
    private function priv($x) { return "priv$x"; }
    public function pub($x) { return "pub$x"; }
    public static function st($x) { return "st$x"; }
    public function __call($n, $a) { return "call:$n"; }
    public function mk($m) { return $this->$m(...); }
}
class B { public function pub($x) { return "B$x"; } }
class D { public function inc(&$v) { $v++; } }
class E { public function named($a, $b = 2) { return "$a-$b"; } }
function r() { echo "R "; return new B; }
$a = new A; $m = 'pub';
$f = $a->$m(...);
var_dump($f instanceof Closure);
echo get_class($f), "|", $f(1), "\n";
$m = 'priv'; $f = $a->$m(...); echo $f(2), "\n";
$f = $a->mk('priv'); echo $f(3), "\n";
$m = 'st'; $f = $a->$m(...); echo $f(4), "\n";
$m = 'nope'; $f = $a->$m(...); echo $f(5), "\n";
$m = 'pub'; $f = r()->$m(...); echo $f(1), $f(2), "\n";
echo (new ReflectionFunction($f))->getName(), "\n";
$d = new D; $m = 'inc'; $f = $d->$m(...); $n = 1; $f($n); echo $n, "\n";
$e = new E; $m = 'named'; $f = $e->$m(...); echo $f(b: 5, a: 1), "\n";
"#);
    assert_eq!(
        out,
        "bool(true)\nClosure|pub1\ncall:priv\npriv3\nst4\ncall:nope\nR B1B2\npub\n2\n1-5\n"
    );
}

/// An unreachable or missing method, a null receiver and a non-string name fail where the
/// closure is created, as `Error`, and leave the variable the result was assigned to untouched.
#[test]
fn test_dynamic_method_first_class_callable_errors_at_creation() {
    let out = compile_and_run(r#"<?php
class C { private function priv() {} public function ok() { return "ok"; } }
class M { public function __call($n, $a) { return "m"; } }
$c = new C; $m = 'ok';
$f = $c->$m(...);
foreach ([[$c, 'priv'], [$c, 'zzz'], [null, 'zzz'], [$c, 5], [new M, 'x']] as [$o, $m]) {
    try { $g = $o->$m(...); echo "created|"; } catch (Error $e) { echo get_class($e), "|"; }
}
echo $f();
"#);
    assert_eq!(out, "Error|Error|Error|Error|created|ok");
}

/// A callable array whose receiver is null is refused like any other unusable pair, also when a
/// class declares `__call()`: the `__call()` forwarder read a class id out of the null payload.
#[test]
fn test_closure_from_null_receiver_pair_with_magic_call_class() {
    let out = compile_and_run(r#"<?php
class A { public function __call($n, $a) { return "call:$n"; } }
$a = new A;
$p = [null, $argc > 0 ? 'pub' : 'x'];
try { $f = Closure::fromCallable($p); echo "created\n"; } catch (Throwable $e) { echo get_class($e), "\n"; }
try { $g = $p(...); echo "created\n"; } catch (Throwable $e) { echo get_class($e), "\n"; }
echo "after\n";
"#);
    assert_eq!(out, "TypeError\nError\nafter\n");
}

/// The receiver a `$object->$method(...)` closure binds is owned by the closure: creating,
/// calling, replacing and dropping them, and a creation that fails, leaves the heap clean.
#[test]
fn test_dynamic_method_first_class_callable_releases_its_bound_receiver() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class Box { public function __construct(public string $v) {} public function get(string $p) { return $p . $this->v; }
    private function hid() { return "h"; } }
$m = 'get';
for ($i = 0; $i < 20; $i++) {
    $f = (new Box("v$i"))->$m(...);
    $g = $f;
    echo $g("-");
    $f = null;
}
echo "\n";
$m = 'hid';
try { $h = (new Box("x"))->$m(...); } catch (Error $e) { echo get_class($e), "\n"; }
unset($g, $f);
"#);
    assert!(out.success, "{}", out.stderr);
    assert!(out.stdout.starts_with("-v0-v1-v2"), "{}", out.stdout);
    assert!(out.stdout.ends_with("-v19\nError\n"), "{}", out.stdout);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Bound-method closures compare equal when they share function and receiver, like php.
#[test]
fn test_bound_method_closures_compare_by_function_and_receiver() {
    let out = compile_and_run(r#"<?php
class E { public function named() {} public static function s() {} }
$e = new E; $m = 'named';
$a = $e->named(...); $b = $e->named(...);
var_dump($a == $b, $a === $b, $a == $e->$m(...), $a == (new E)->named(...));
var_dump(E::s(...) == E::s(...), strlen(...) == strlen(...), Closure::fromCallable([$e, 'named']) == $a);
$f = function () {}; $g = $f; var_dump($f == $g, $f == function () {});
"#);
    assert_eq!(out, "bool(true)\nbool(false)\nbool(true)\nbool(false)\nbool(true)\nbool(true)\nbool(true)\nbool(true)\nbool(false)\n");
}

/// A refused `$o->$m(...)` / `Closure::fromCallable()` raises php's own wording at creation.
#[test]
fn test_dynamic_method_first_class_callable_uses_php_error_wording() {
    let out = compile_and_run(r#"<?php
class C { public function pub() {} private function priv() {} }
class M { public function __call($n, $a) { return $n; } }
class S { function t($o, $m) { try { $o->$m(...); } catch (Error $e) { echo "S:", $e->getMessage(), "\n"; } } }
function t($f) { try { $f(); echo "ok\n"; } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
$c = new C; $m = 'priv';
t(fn() => $c->$m(...));
$m = 'zzz'; t(fn() => $c->$m(...));
$n = null; $m = 'x'; t(fn() => $n->$m(...));
$s = 'str'; t(fn() => $s->$m(...));
$k = 5; t(fn() => $c->$k(...));
$mo = new M; t(fn() => $mo->$k(...));
$m = 'priv'; (new S)->t($c, $m);
t(fn() => Closure::fromCallable([$c, 'priv']));
t(fn() => Closure::fromCallable([$c, 'zzz']));
t(fn() => [$c, 'priv'](...));
"#);
    assert_eq!(out, "Error: Call to private method C::priv() from global scope
Error: Call to undefined method C::zzz()
Error: Call to a member function x() on null
Error: Call to a member function x() on string
Error: Method name must be a string
Error: Method name must be a string
S:Call to private method C::priv() from scope S
TypeError: Failed to create closure from callable: cannot access private method C::priv()
TypeError: Failed to create closure from callable: class C does not have a method \"zzz\"
Error: Call to private method C::priv() from global scope
");
}
