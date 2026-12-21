//! Purpose:
//! Regression tests for methods the compiler or runtime dispatches implicitly on a borrowed `$this`.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime implicit_dispatch_receiver` through Rust's harness.
//!
//! Key details:
//! - Each accessor drops the last owner of its own receiver (`$obj = null`) and then reads the
//!   freed storage back; the dispatch must keep the receiver alive for the whole method.
//! - Expected output comes from `php -n`; `--heap-debug` poisons freed blocks so a stale read
//!   shows as garbage or a crash, and the leak summary must stay clean.

use crate::support::*;

/// Runs one fixture under heap diagnostics and compares stdout with PHP's output.
fn check_receiver_lease(source: &str, expected: &str) {
    let output = compile_and_run_with_heap_debug(source);
    assert!(output.success, "program failed: {:?} {}", output.status, output.stderr);
    assert_eq!(output.stdout, expected, "stderr: {}", output.stderr);
    assert!(
        output.stderr.contains("HEAP DEBUG: leak summary: clean"),
        "the receiver lease must be released: {}", output.stderr
    );
}

/// `x1` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_magic_get_drops_last_owner() {
    let source = r#"<?php
class A {
  public $a = 1; public $b = 2; public $c = 3;
  function __get($n) {
    global $obj; $obj = null;                 // last owner dropped: receiver freed while running
    $spray = [];
    for ($i = 0; $i < 8; $i++) { $spray[] = str_repeat("A", 40 + ($n === "zz" ? 0 : 0)); }  // reclaim the freed block
    return $this->a;                           // reads from reclaimed storage
  }
}
$obj = new A;
var_dump($obj->nope);
echo "ok\n";
"#;
    check_receiver_lease(source, "int(1)\nok\n");
}

/// `t1` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_magic_get_echo_drops_last_owner() {
    let source = r#"<?php
class A {
  public $d = "init";
  function __get($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __unset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); echo "unset d=", $this->d, "\n"; }
  function __invoke() { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __toString(): string { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
}
$obj = new A; $obj->d = str_repeat("orig", 10); echo $obj->nope, "\n";
echo "ok\n";
"#;
    check_receiver_lease(source, "origorigorigorigorigorigorigorigorigorig\nok\n");
}

/// `s1` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_magic_set_drops_last_owner() {
    let source = r#"<?php
class A {
  public $d = [];
  function __set($n, $v) { global $obj; $obj = null; $junk = str_repeat("J", 24); $this->d[$n] = $v; echo "in set ", count($this->d), "\n"; }
  function __destruct() { echo "~A\n"; }
}
$obj = new A; $obj->nope = str_repeat("w", 20);
echo "after set\n";
"#;
    check_receiver_lease(source, "in set 1\n~A\nafter set\n");
}

/// `s2` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_magic_set_reads_this_after_drop() {
    let source = r#"<?php
class A {
  public $d = "init";
  function __set($n, $v) { global $obj; $obj = null; $junk = str_repeat("J", 40); echo "d=", $this->d, "\n"; $this->d = $v; }
}
function run() { global $obj; $obj = new A; $obj->d = str_repeat("orig", 10); $obj->nope = str_repeat("w", 20); }
run();
echo "after set\n";
"#;
    check_receiver_lease(source, "d=origorigorigorigorigorigorigorigorigorig\nafter set\n");
}

/// `t2` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_magic_isset_drops_last_owner() {
    let source = r#"<?php
class A {
  public $d = "init";
  function __get($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __isset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d != ""; }
  function __unset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); echo "unset d=", $this->d, "\n"; }
  function __invoke() { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __toString(): string { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
}
$obj = new A; $obj->d = str_repeat("orig", 10); var_dump(isset($obj->nope));
echo "ok\n";
"#;
    check_receiver_lease(source, "bool(true)\nok\n");
}

/// `t3` probe (without `__isset`, which a separate defect makes `unset()` call): an implicitly
/// dispatched `__unset` drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_magic_unset_drops_last_owner() {
    let source = r#"<?php
class A {
  public $d = "init";
  function __get($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __unset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); echo "unset d=", $this->d, "\n"; }
  function __invoke() { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __toString(): string { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
}
$obj = new A; $obj->d = str_repeat("orig", 10); unset($obj->nope);
echo "ok\n";
"#;
    check_receiver_lease(source, "unset d=origorigorigorigorigorigorigorigorigorig\nok\n");
}

/// `t5` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_to_string_interpolation_drops_last_owner() {
    let source = r#"<?php
class A {
  public $d = "init";
  function __get($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __isset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d != ""; }
  function __unset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); echo "unset d=", $this->d, "\n"; }
  function __invoke() { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __toString(): string { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
}
$obj = new A; $obj->d = str_repeat("orig", 10); echo "$obj", "\n";
echo "ok\n";
"#;
    check_receiver_lease(source, "origorigorigorigorigorigorigorigorigorig\nok\n");
}

/// `t6` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_to_string_concat_drops_last_owner() {
    let source = r#"<?php
class A {
  public $d = "init";
  function __get($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __isset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d != ""; }
  function __unset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); echo "unset d=", $this->d, "\n"; }
  function __invoke() { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __toString(): string { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
}
$obj = new A; $obj->d = str_repeat("orig", 10); echo $obj . "!", "\n";
echo "ok\n";
"#;
    check_receiver_lease(source, "origorigorigorigorigorigorigorigorigorig!\nok\n");
}

/// `t7` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_to_string_cast_drops_last_owner() {
    let source = r#"<?php
class A {
  public $d = "init";
  function __get($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __isset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d != ""; }
  function __unset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); echo "unset d=", $this->d, "\n"; }
  function __invoke() { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __toString(): string { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
}
$obj = new A; $obj->d = str_repeat("orig", 10); echo strlen((string)$obj), "\n";
echo "ok\n";
"#;
    check_receiver_lease(source, "40\nok\n");
}

/// `t9` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_to_string_str_replace_drops_last_owner() {
    let source = r#"<?php
class A {
  public $d = "init";
  function __get($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __isset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d != ""; }
  function __unset($n) { global $obj; $obj = null; $junk = str_repeat("J", 40); echo "unset d=", $this->d, "\n"; }
  function __invoke() { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function __toString(): string { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
}
$obj = new A; $obj->d = str_repeat("orig", 10); echo str_replace("o", "0", $obj), "\n";
echo "ok\n";
"#;
    check_receiver_lease(source, "0rig0rig0rig0rig0rig0rig0rig0rig0rig0rig\nok\n");
}

/// `m1` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_countable_count_drops_last_owner() {
    let source = r#"<?php
class A implements Countable {
  public $d = "init"; public $e = 1; public $f = 2;
  function kill() { global $obj; $obj = null; $s = []; for ($i=0;$i<6;$i++) $s[] = str_repeat("J", 40); return $s; }
function count(): int { $this->kill(); return strlen($this->d); }
}
$obj = new A; $obj->d = str_repeat("orig", 10);
echo count($obj), "\n";
echo "ok\n";
"#;
    check_receiver_lease(source, "40\nok\n");
}

/// `m2` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_json_serializable_drops_last_owner() {
    let source = r#"<?php
class A implements JsonSerializable {
  public $d = "init"; public $e = 1; public $f = 2;
  function kill() { global $obj; $obj = null; $s = []; for ($i=0;$i<6;$i++) $s[] = str_repeat("J", 40); return $s; }
function jsonSerialize(): mixed { $this->kill(); return $this->d; }
}
$obj = new A; $obj->d = str_repeat("orig", 10);
echo json_encode($obj), "\n";
echo "ok\n";
"#;
    check_receiver_lease(source, "\"origorigorigorigorigorigorigorigorigorig\"\nok\n");
}

/// `m5` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_debug_info_var_dump_drops_last_owner() {
    let source = r#"<?php
class A  {
  public $d = "init"; public $e = 1; public $f = 2;
  function kill() { global $obj; $obj = null; $s = []; for ($i=0;$i<6;$i++) $s[] = str_repeat("J", 40); return $s; }
function __debugInfo() { $this->kill(); return ["d" => $this->d]; }
}
$obj = new A; $obj->d = str_repeat("orig", 10);
var_dump($obj);
echo "ok\n";
"#;
    check_receiver_lease(source, "object(A)#1 (1) {\n  [\"d\"]=>\n  string(40) \"origorigorigorigorigorigorigorigorigorig\"\n}\nok\n");
}

/// `m9` probe: an implicitly dispatched accessor drops the last owner of its receiver.
#[test]
fn test_implicit_dispatch_serialize_hook_drops_last_owner() {
    let source = r#"<?php
class A  {
  public $d = "init"; public $e = 1; public $f = 2;
  function kill() { global $obj; $obj = null; $s = []; for ($i=0;$i<6;$i++) $s[] = str_repeat("J", 40); return $s; }
function __serialize(): array { $this->kill(); return ["d" => $this->d]; }
}
$obj = new A; $obj->d = str_repeat("orig", 10);
echo serialize($obj), "\n";
echo "ok\n";
"#;
    check_receiver_lease(source, "O:1:\"A\":1:{s:1:\"d\";s:40:\"origorigorigorigorigorigorigorigorigorig\";}\nok\n");
}

/// `Serializable::serialize()` is dispatched implicitly by `serialize()` on a borrowed receiver.
/// (php additionally prints its Serializable deprecation notice at class declaration, which the
/// compiler does not; only the dispatch is under test.)
#[test]
fn test_implicit_dispatch_serializable_serialize_drops_last_owner() {
    let source = r#"<?php
class S implements Serializable {
  public $d = "";
  function serialize() { global $obj; $obj = null; $junk = str_repeat("J", 40); return $this->d; }
  function unserialize($s) { }
}
$obj = new S; $obj->d = str_repeat("orig", 10);
echo serialize($obj), "\n";
echo "ok\n";
"#;
    check_receiver_lease(
        source,
        "C:1:\"S\":40:{origorigorigorigorigorigorigorigorigorig}\nok\n",
    );
}
