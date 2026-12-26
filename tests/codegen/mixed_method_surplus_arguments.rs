//! Purpose:
//! Regression for a method call on a gradual receiver whose name is also declared by an unrelated
//! one-parameter by-reference method.
//!
//! Called from:
//! - `cargo test --test codegen_tests mixed_method_surplus_arguments` through Rust's test harness.
//!
//! Key details:
//! - A one-parameter `Lexer::getType(string &$value)` lent its by-reference shape to
//!   `$extractor->getType($class, $property, $context)` on a `mixed` receiver; with the interpreter
//!   linked the call kept one operand and every real three-parameter `getType` raised
//!   "Too few arguments" (Symfony Demo blog search).
//! - Expected output is real php 8.5 output.

use crate::support::{compile_and_run, with_eval};

/// The same method name on unrelated classes with different arities and by-reference parameters,
/// reached through a `mixed` receiver, a dynamic name and a spread with positional and named keys.
#[test]
fn test_mixed_receiver_keeps_every_argument_beside_a_by_ref_homonym() {
    // The computed `eval()` at the end is what links the interpreter the regression needs.
    let _eval = with_eval();
    let out = compile_and_run(
        r#"<?php
final class Ctor { public function getType(string $class, string $property, array $context = []): ?string { return "ctor:$class:$property:" . count($context); } }
final class Skip { public function getType(string $class, string $property, array $context = []): ?string { return null; } }
final class One { public function getType(object $t): string { return "one"; } }
final class None { public function getType(): string { return "none"; } }
abstract class Lexer { abstract protected function getType(string &$value); public function run(string $s) { return $this->getType($s) . $s; } }
class MyLexer extends Lexer { protected function getType(string &$value) { $value .= "!"; return 7; } }
class Info {
    public function __construct(private iterable $xs) {}
    public function direct(string $c, string $p, array $ctx = []): ?string {
        foreach ($this->xs as $e) { if (null !== $v = $e->getType($c, $p, $ctx)) return $v; }
        return null;
    }
    public function one(object $o): ?string {
        foreach ($this->xs as $e) { return $e->getType($o); }
        return null;
    }
    public function zero(): ?string {
        foreach ($this->xs as $e) { return $e->getType(); }
        return null;
    }
    public function dynamic(string $m, array $args): mixed {
        foreach ($this->xs as $e) { if (null !== $v = $e->{$m}(...$args)) return $v; }
        return null;
    }
}
$i = new Info([new Skip(), new Ctor()]);
echo $i->direct("A", "b", [1, 2]), "\n";
echo $i->direct("A", "b"), "\n";
echo $i->dynamic('getType', ["A", "b", [1]]), "\n";
echo $i->dynamic('getType', ["A", "b"]), "\n";
echo $i->dynamic('getType', ['property' => "p", 'class' => "C"]), "\n";
echo (new Info([new One()]))->one(new stdClass), "\n";
echo (new Info([new None()]))->zero(), "\n";
echo (new MyLexer)->run("x"), "\n";
$ev = $argc > 5 ? "return 2;" : "return 1;";
echo eval($ev), "\n";
"#,
    );
    assert_eq!(
        out,
        "ctor:A:b:2\nctor:A:b:0\nctor:A:b:1\nctor:A:b:0\nctor:C:p:0\none\nnone\n7x!\n1\n"
    );
}

/// Homonym methods that disagree on a parameter each receive the argument their own way: a scalar
/// taken by reference is converted and written back, an object or an untyped value passes as is.
#[test]
fn test_mixed_receiver_binds_scalar_reference_only_for_the_method_that_takes_one() {
    let out = compile_and_run(
        r#"<?php
final class One { public function getType(object $t): string { return "one" . get_class($t); } }
final class Two { public function getType($v): string { return gettype($v); } }
class MyLexer { public function getType(string &$value) { $value .= "!"; return 7; } }
class Cnt { public function getType(int &$n) { $n += 5; return "cnt"; } }
class Zero { public function getType() { return "zero"; } }
function f(mixed $e, $o) { $r = $e->getType($o); return $r . "|" . (is_object($o) ? "obj" : var_export($o, true)); }
echo f(new One, new stdClass), "\n", f(new Two, 5), "\n", f(new Two, new stdClass), "\n", f(new MyLexer, "a"), "\n", f(new MyLexer, 12), "\n", f(new Cnt, 3), "\n", f(new Cnt, "4"), "\n", f(new Zero, [1]), "\n";
foreach ([new Two, new MyLexer, new Cnt] as $e) { $x = "7"; echo $e->getType($x), $x, "\n"; }
try { f(new MyLexer, []); } catch (TypeError $t) { echo explode(', called', $t->getMessage())[0], "\n"; }
"#,
    );
    assert_eq!(
        out,
        r##"onestdClass|obj
integer|5
object|obj
7|'a!'
7|'12!'
cnt|8
cnt|9
zero|array (
  0 => 1,
)
string7
77!
cnt12
MyLexer::getType(): Argument #1 ($value) must be of type string, array given
"##
    );
}

/// A class's own code reaches its private methods on a subclass instance held in a `mixed` slot,
/// omitted optional parameters included; code of another class does not.
#[test]
fn test_mixed_receiver_of_a_subclass_reaches_the_lexical_private_method() {
    let out = compile_and_run(
        r#"<?php
class P {
    private function l(array &$v, array &$w = []): string { $v['c'] = 1; return 'P' . static::class; }
    private function n(int $a, int $b = 4): int { return $a + $b; }
    public function run(mixed $s) { $a = []; return $s->l($a) . json_encode($a) . $s->n(1) . $s->n(1, 2); }
    public function each(array $all) { $r = []; foreach ($all as $o) { $r[] = $o->n(5); } return implode(',', $r); }
}
class A extends P {}
final class B extends A { public function other() { return 1; } }
class C extends P { public function n(int $a, int $b = 1): int { return $a * $b; } }
class Q { public function n(int $a) { return -$a; } }
$p = new P;
foreach ([new P, new A, new B] as $o) { echo $p->run($o), "|", $o->run($o), "\n"; }
echo $p->each([new P, new A, new B, new Q]), "\n";
class Out { public function t(mixed $o) { return $o->n(1); } }
try { echo (new Out)->t(new A), "\n"; } catch (Error $e) { echo get_class($e), "\n"; }
"#,
    );
    assert_eq!(
        out,
        r##"PP{"c":1}53|PP{"c":1}53
PA{"c":1}53|PA{"c":1}53
PB{"c":1}53|PB{"c":1}53
9,9,9,-5
Error
"##
    );
}
