//! Purpose:
//! End-to-end tests for a call to a missing method or function whose value the code around it uses.
//!
//! Called from:
//! - `cargo test --test codegen_tests_oop undefined_call_results` through Rust's test harness.
//!
//! Key details:
//! - The call throws php's `Error` when it runs, so its value must fit whatever type the code
//!   around it expects: return type, argument, assignment, ternary arm and match arm.
//! - Expected output was taken from the PHP 8.5 reference binary.

use crate::support::*;

/// Every value position of a missing `$this->`, `self::`, `static::` or `C::` method and of a missing function compiles and throws php's `Error`.
#[test]
fn test_missing_method_results_fit_the_expected_type() {
    let out = compile_and_run(
        r#"<?php
interface Plat {} class PA implements Plat {}
function takes(Plat $p): string { return get_class($p); }
class S {
    private function hidden(): Plat { return new PA; }
    public function ret(array $p): Plat { if ($p) { return $this->createIt(1); } return new PA; }
    public function arg(array $p): string { if ($p) { return takes($this->createIt()); } return "no"; }
    public function assign(array $p): Plat { if ($p) { $x = $this->createIt(); return $x; } return new PA; }
    public function tern(array $p): Plat { return $p ? $this->createIt() : new PA; }
    public function mat(array $p): Plat { return match (true) { (bool) $p => $this->createIt(), default => new PA }; }
    public function sret(array $p): Plat { if ($p) { return self::makeIt(); } return new PA; }
    public function stat(array $p): Plat { if ($p) { return static::makeIt(2); } return new PA; }
    public function sarg(array $p): string { if ($p) { return takes(S::makeIt()); } return "no"; }
    public function stern(array $p): Plat { return $p ? self::makeIt() : new PA; }
    public function smat(array $p): Plat { return match (count($p)) { 0 => new PA, default => S::makeIt() }; }
    public function fret(array $p): Plat { if ($p) { return no_such_function_at_all(); } return new PA; }
    public function iret(array $p): int { if ($p) { return $this->createIt(); } return 1; }
    public function strret(array $p): string { return $p ? $this->createIt() : "s"; }
    public function arr(array $p): array { return $p ? $this->createIt() : []; }
    public function fl(array $p): float { return $p ? self::makeIt() : 1.5; }
    public function bl(array $p): bool { return $p ? $this->createIt() : true; }
}
$s = new S; $on = array_slice([1], 0, $argc);
foreach (['ret','arg','assign','tern','mat','sret','stat','sarg','stern','smat','fret','iret','strret','arr','fl','bl'] as $m) {
    var_dump(is_object($s->$m([])) ? "obj" : $s->$m([]));
    try { $s->$m($on); echo "no error\n"; } catch (Error $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
}
"#,
    );
    assert_eq!(out, "string(3) \"obj\"\nError: Call to undefined method S::createIt()\nstring(2) \"no\"\nError: Call to undefined method S::createIt()\nstring(3) \"obj\"\nError: Call to undefined method S::createIt()\nstring(3) \"obj\"\nError: Call to undefined method S::createIt()\nstring(3) \"obj\"\nError: Call to undefined method S::createIt()\nstring(3) \"obj\"\nError: Call to undefined method S::makeIt()\nstring(3) \"obj\"\nError: Call to undefined method S::makeIt()\nstring(2) \"no\"\nError: Call to undefined method S::makeIt()\nstring(3) \"obj\"\nError: Call to undefined method S::makeIt()\nstring(3) \"obj\"\nError: Call to undefined method S::makeIt()\nstring(3) \"obj\"\nError: Call to undefined function no_such_function_at_all()\nint(1)\nError: Call to undefined method S::createIt()\nstring(1) \"s\"\nError: Call to undefined method S::createIt()\narray(0) {\n}\nError: Call to undefined method S::createIt()\nfloat(1.5)\nError: Call to undefined method S::makeIt()\nbool(true)\nError: Call to undefined method S::createIt()\n");
}

/// `static::m()` on a class with `__callStatic` keeps calling it, from a static and from an
/// instance method, although the class has no subclass and no `m()`.
#[test]
fn test_static_call_to_a_missing_method_keeps_call_static() {
    let out = compile_and_run(
        r#"<?php
class Fwd {
    public static function __callStatic(string $n, array $a): string { return "static:$n:" . count($a); }
    public static function go(): string { return static::nope(1, 2); }
    public function inst(): string { return static::other(3); }
}
echo Fwd::go(), "\n", (new Fwd)->inst(), "\n";
"#,
    );
    assert_eq!(out, "static:nope:2\nstatic:other:1\n");
}
