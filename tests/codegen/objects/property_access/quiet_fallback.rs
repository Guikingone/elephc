//! Purpose:
//! Regression tests for quiet property fetches (`??`, `??=`, `unset($o->p[$k])`) whose per-class
//! hash and `__get` arms are shared by one helper, and for the outlined cold tails of failing
//! member calls.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output was produced by php 8.5 on the same source.
//! - At least three classes with dynamic storage or `__get` are needed for the arms to be shared.

use super::*;

/// Quiet fetches on boxed receivers answer the same through the shared per-class arms, for typed,
/// dynamic, magic, scalar and null receivers, without leaking.
#[test]
fn test_quiet_property_fetch_shared_class_arms_match_php() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
#[\AllowDynamicProperties]
class Bag {}
class Holder { private array $listeners = []; public ?string $name = "n";
    public function add($e, $k, $v) { $this->listeners[$e][$k] = $v; }
    public function drop($e, $k) { unset($this->listeners[$e][$k]); }
    public function dump() { echo json_encode($this->listeners), "\n"; } }
class Sub extends Holder {}
class Other { private array $listeners = ["z" => [1 => 2]]; public function drop($k) { unset($this->listeners["z"][$k]); echo json_encode($this->listeners), "\n"; } }
class Magic { private $d = []; public function __get($n) { echo "get $n\n"; return $this->d[$n] ?? null; } public function __isset($n) { echo "isset $n\n"; return isset($this->d[$n]); } }
function quiet($o) { return $o->listeners ?? "none"; }
function coal($o, $n) { return $o->$n ?? "nothing"; }
function fill($o, $n) { $o->$n ??= "filled"; return $o->$n; }
$h = $argc > 0 ? new Sub : new Bag;
$h->add("a", "x", 1); $h->add("a", "y", 2); $h->drop("a", "x"); $h->dump();
$o = new Other; $o->drop(1);
$b = new Bag; $b->listeners = [1];
foreach ([$h, $o, $b, new Magic, 5, null] as $x) { var_dump(quiet($x)); var_dump(coal($x, "name")); }
echo fill(new Bag, "q"), "\n";
echo fill(new Holder, "name"), "\n";
"#,
    );
    assert!(out.success, "stdout={:?}\nstderr={}", out.stdout, out.stderr);
    assert_eq!(
        out.stdout,
        "{\"a\":{\"y\":2}}\n{\"z\":[]}\nstring(4) \"none\"\nstring(1) \"n\"\nstring(4) \"none\"\nstring(7) \"nothing\"\narray(1) {\n  [0]=>\n  int(1)\n}\nstring(7) \"nothing\"\nisset listeners\nstring(4) \"none\"\nisset name\nstring(7) \"nothing\"\nstring(4) \"none\"\nstring(7) \"nothing\"\nstring(4) \"none\"\nstring(7) \"nothing\"\nfilled\nn\n",
        "{}",
        out.stderr
    );
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Failing member calls raise php's `Error` messages through the shared helpers: a non-object
/// receiver, a `null` receiver, an undefined method and a short argument list.
#[test]
fn test_failing_member_calls_share_their_throw_tails() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
class A { public function two($a, $b) { return 1; } }
class B { public function two($a) { return 2; } }
class C { public function other() { return 3; } }
function call($x) { try { return $x->two(1); } catch (ArgumentCountError $e) { return get_class($e) . ": " . explode(",", $e->getMessage())[0]; } catch (Error $e) { return get_class($e) . ": " . explode(",", $e->getMessage())[0] . " @" . $e->getLine(); } }
function call2($x) { try { return $x->nope(); } catch (Error $e) { return get_class($e) . ": " . $e->getMessage(); } }
foreach ([new A, new B, new C, 5, "s", 1.5, true, null, [1], fn() => 1] as $x) { echo call($x), "\n"; echo call2($x), "\n"; }
"#,
    );
    assert!(out.success, "stdout={:?}\nstderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, include_str!("fixtures/failing_member_calls.out"), "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
