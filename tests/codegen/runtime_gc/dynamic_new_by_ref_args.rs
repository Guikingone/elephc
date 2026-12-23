//! Purpose:
//! Regression tests for `new $class($local)` with by-reference constructor parameters.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime` through Rust's test harness.
//!
//! Key details:
//! - The class is chosen at run time, so the local must already be a reference cell when the
//!   construction branches on it. Expected outputs are `php -n`'s; heap must be clean.

use crate::support::compile_and_run_with_heap_debug;

/// Asserts the output and a clean heap for one program.
fn assert_clean_output(source: &str, expected: &str) {
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "stdout={} stderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, expected, "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// An untyped by-reference promoted parameter binds the caller local.
#[test]
fn test_dynamic_new_by_ref_untyped_promoted() {
    assert_clean_output(
        r#"<?php
class Prom { public function __construct(public int &$value) {} }
class PromU { public function __construct(public &$value) {} }
class PromA { public function __construct(private array &$list) {} function add($v) { $this->list[] = $v; } }
class Keep { public $r; public function __construct(&$x) { $this->r = &$x; $x = 'ctor'; } }
class Typed { public function __construct(int &$x, string $s = 'd') { $x += 5; echo "[$s]"; } }
class Arr { public function __construct(array &$x) { $x[] = 'added'; } }
class Val { public $v; public function __construct($x) { $this->v = $x; $x = 'lost'; } }
class Child extends Prom {} class Fwd { public $i; public function __construct($c, &$x) { $this->i = new $c($x); } }
class Vari { public function __construct(&...$xs) { foreach ($xs as &$x) $x .= '!'; } }
function pick(string ...$c) { return $c[count($c) - 1]; }
$c = pick('PromU'); $u = 'a'; $o = new $c($u); $u = 'b'; echo $o->value, ' '; $o->value = [1]; echo json_encode($u), "\n";
"#,
        "b [1]\n",
    );
}

/// A by-reference promoted array parameter keeps binding the caller local after construction.
#[test]
fn test_dynamic_new_by_ref_array_promoted() {
    assert_clean_output(
        r#"<?php
class Prom { public function __construct(public int &$value) {} }
class PromU { public function __construct(public &$value) {} }
class PromA { public function __construct(private array &$list) {} function add($v) { $this->list[] = $v; } }
class Keep { public $r; public function __construct(&$x) { $this->r = &$x; $x = 'ctor'; } }
class Typed { public function __construct(int &$x, string $s = 'd') { $x += 5; echo "[$s]"; } }
class Arr { public function __construct(array &$x) { $x[] = 'added'; } }
class Val { public $v; public function __construct($x) { $this->v = $x; $x = 'lost'; } }
class Child extends Prom {} class Fwd { public $i; public function __construct($c, &$x) { $this->i = new $c($x); } }
class Vari { public function __construct(&...$xs) { foreach ($xs as &$x) $x .= '!'; } }
function pick(string ...$c) { return $c[count($c) - 1]; }
$c = pick('PromA'); $l = [1]; $o = new $c($l); $o->add(2); $l[] = 3; $o->add(4); echo json_encode($l), "\n";
"#,
        "[1,2,3,4]\n",
    );
}

/// A constructor that keeps `&$x` in a property binds the caller local.
#[test]
fn test_dynamic_new_by_ref_retained_reference() {
    assert_clean_output(
        r#"<?php
class Prom { public function __construct(public int &$value) {} }
class PromU { public function __construct(public &$value) {} }
class PromA { public function __construct(private array &$list) {} function add($v) { $this->list[] = $v; } }
class Keep { public $r; public function __construct(&$x) { $this->r = &$x; $x = 'ctor'; } }
class Typed { public function __construct(int &$x, string $s = 'd') { $x += 5; echo "[$s]"; } }
class Arr { public function __construct(array &$x) { $x[] = 'added'; } }
class Val { public $v; public function __construct($x) { $this->v = $x; $x = 'lost'; } }
class Child extends Prom {} class Fwd { public $i; public function __construct($c, &$x) { $this->i = new $c($x); } }
class Vari { public function __construct(&...$xs) { foreach ($xs as &$x) $x .= '!'; } }
function pick(string ...$c) { return $c[count($c) - 1]; }
$c = pick('Keep'); $k = 'start'; $o = new $c($k); echo $k, ' '; $o->r = 'via'; echo $k, ' '; $k = 'back'; echo $o->r, "\n";
"#,
        "ctor via back\n",
    );
}

/// Several sites over runtime classes reuse one reference cell per local.
#[test]
fn test_dynamic_new_by_ref_repeated_sites() {
    assert_clean_output(
        r#"<?php
class R { public function __construct(&$x) { $x++; } }
class S { public function __construct(&$x) { $x .= 's'; } }
function two(string $a, string $b) { $n = 1; $s = 'k'; new $a($n); new $b($s); new $a($n); return $n . $s; }
echo two($argc > 0 ? 'R' : 'S', $argc > 0 ? 'S' : 'R'), "\n";
"#,
        "3ks\n",
    );
}
