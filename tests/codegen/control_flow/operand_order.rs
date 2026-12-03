//! Purpose:
//! Regression tests for the operand order of `$x OP= rhs` and `$x = $x OP rhs` when `rhs`
//! writes `$x`.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Property, element and static-property updates (`$o->p += rhs`) read their place after the
//!   right operand too, while a non-variable left operand of a binary is fetched before it.
//! - PHP reads a plain variable operand after evaluating the right operand, in statements and
//!   in expressions alike, so the value an
//!   assignment, a by-reference argument, a `global` import or a by-reference closure capture
//!   stores in `$x` is the one combined. `$s .= ($s = "y")` used to concatenate a released
//!   string. Expected output comes from php.

use crate::support::*;

#[test]
fn test_compound_assignment_reads_variable_after_right_operand_like_php() {
    let source = r#"<?php
function f() { global $n; $n = 5; return 1; }
$n = 1;
$n += f();
var_dump($n);
$a = 1; $a += ($a = 5); var_dump($a);
$s = "x"; $s .= ($s = "y"); var_dump($s);
function g(&$r) { $r = 100; return 2; }
$m = 1; $m *= g($m); var_dump($m);
$c = 3; $fn = function () use (&$c) { $c = 7; return 1; }; $c -= $fn(); var_dump($c);
$t = "ab"; $t .= strtoupper($t); var_dump($t);
$q = 2; $q = $q ?? f(); var_dump($q);
function loc(int $k) { $v = "a$k"; $v = $v . ($v = "z"); return $v; }
var_dump(loc(4));
$n = 1; echo $n + f(), "\n";
$s = "x"; echo $s . ($s = "y"), "\n";
$a = 1; var_dump($a + ($a = 5));
$k = 3; var_dump($k < ($k = 1));
function rq(&$z) { $z = "Q"; return "r"; }
$p = "p"; echo $p . rq($p), "\n";
$i = 1; echo $i + $i++, "\n";
"#;
    let expected = "int(6)\nint(10)\nstring(2) \"yy\"\nint(200)\nint(6)\nstring(4) \"abAB\"\nint(2)\nstring(2) \"zz\"\n6\nyy\nint(10)\nbool(false)\nQr\n3\n";
    for out in [compile_and_run_with_heap_debug(source), without_ir_opt(|| compile_and_run_with_heap_debug(source))] {
        assert!(out.success, "{}", out.stderr);
        assert_eq!(out.stdout, expected);
        assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
    }
}

/// Review cases: reference aliases, hooks that run user code, destructor timing of the operand,
/// `xor`, and an assignment as the left operand.
#[test]
fn test_operand_order_through_aliases_hooks_and_destructors_matches_php() {
    let source = r#"<?php
class D { public $id; function __construct($id) { $this->id = $id; echo "ctor $id\n"; }
    function __toString(): string { return "D{$this->id}"; } function __destruct() { echo "dtor {$this->id}\n"; } }
function mk($id) { global $s; $s = $s . "!"; return new D($id); }
$s = "a"; $s .= mk(1); echo "after1 $s\n";
function t17() { $a = "x"; $b = &$a; return $a . ($b = "y"); }
var_dump(t17());
function t19() { $a = 1; $b = &$a; $a += ($b = 7); return $a; }
var_dump(t19());
function t21() { $a = 1; $b = &$a; return $a + $b++; }
var_dump(t21());
class O implements ArrayAccess {
    function offsetGet(mixed $k): mixed { global $n1; $n1 = 100; return 1; }
    function offsetExists(mixed $k): bool { return true; }
    function offsetSet(mixed $k, mixed $v): void {}
    function offsetUnset(mixed $k): void {}
}
$o = new O; $n1 = 1; var_dump($n1 + $o[0]);
class T { function __toString(): string { global $n2; $n2 = 100; return "1"; } }
$t = new T; $n2 = 1; var_dump($n2 . "<$t>");
class K { function __clone() { global $n3; $n3 = 100; } }
$k = new K; $n3 = 1; var_dump($n3 + ((clone $k) instanceof K ? 1 : 0));
$b = true; var_dump($b xor ($b = false));
$u = "x"; echo ($u = "y") . ($u = "w"), "\n";
echo "end\n";
"#;
    let expected = "ctor 1\ndtor 1\nafter1 a!D1\nstring(2) \"yy\"\nint(14)\nint(3)\nint(101)\nstring(6) \"100<1>\"\nint(101)\nbool(false)\nyw\nend\n";
    for out in [compile_and_run_with_heap_debug(source), without_ir_opt(|| compile_and_run_with_heap_debug(source))] {
        assert!(out.success, "{}", out.stderr);
        assert_eq!(out.stdout, expected);
        assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
    }
}

/// Property, element and static-property updates read their place after the right operand,
/// a non-variable left operand is fetched before it, and a two-part interpolation is one concat.
#[test]
fn test_place_updates_and_two_part_interpolation_follow_php_operand_order() {
    let source = r#"<?php
class P { public $p = 1; public $s = "ps"; public static $sp = 1; public static $ss = "ss"; public $arr = [1];
  function t(int $n) {
    $this->p += ($this->p = 5); echo $this->p, "\n";
    $this->s = "a" . $n; $this->s .= ($this->s = "b" . $n); echo $this->s, "\n";
    $this->arr[0] += ($this->arr[0] = 5); echo $this->arr[0], "\n";
    echo self::$sp + (self::$sp = 5), "\n";
    self::$sp = 1; self::$sp += (self::$sp = 5); echo self::$sp, "\n";
    self::$ss = "ss" . $n; echo self::$ss . (self::$ss = "tt" . $n), "\n";
    self::$ss = "ss" . $n; self::$ss .= (self::$ss = "tt" . $n); echo self::$ss, "\n";
    $this->s = "ps" . $n; echo $this->s . ($this->s = "x" . $n), "\n";
  }
}
(new P)->t(1);
function f(int $n) {
  $arr = [1, 2]; $arr[0] += ($arr[0] = 5); echo $arr[0], "\n";
  $h = ["k" => "a" . $n]; $h["k"] .= ($h["k"] = "b" . $n); echo $h["k"], "\n";
  $i = 0; $arr[$i] *= ($arr[$i] = 3); echo $arr[0], "\n";
  $a = "old" . $n; $g = function () use (&$a, $n) { $a = "new" . $n; return "F"; };
  echo "$a{$g()}", "\n";
  $a = "old" . $n; echo "{$a}-{$g()}", "\n";
  $a = "old" . $n; echo "pre $a{$g()}", "\n";
  $a = "old" . $n; echo "$a{$g()}$a", "\n";
  $s = "q" . $n; echo "$s$s", "|$s", "\n";
}
f(1);
"#;
    let expected = "10\nb1b1\n10\n6\n10\nss1tt1\ntt1tt1\nps1x1\n10\nb1b1\n9\nnew1F\nold1-F\npre old1F\nold1Fnew1\nq1q1|q1\n";
    for out in [compile_and_run_with_heap_debug(source), without_ir_opt(|| compile_and_run_with_heap_debug(source))] {
        assert!(out.success, "{}", out.stderr);
        assert_eq!(out.stdout, expected);
        assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
    }
}

/// An object variable's `__toString` on the right may overwrite the place a property, static
/// property or element left operand borrows; the left value must survive it.
#[test]
fn test_borrowed_place_left_operand_survives_right_object_conversion() {
    let source = r#"<?php
class H { public static string $s = "ss"; public static $m = "mm"; public static array $a = ["e"]; public string $p = "pp"; }
class TS { public $h; public int $n;
  function __construct(H $h, int $n) { $this->h = $h; $this->n = $n; }
  function __toString(): string { H::$s = "S" . $this->n; H::$m = "M" . $this->n; H::$a[0] = "A" . $this->n; $this->h->p = "P" . $this->n; return "T"; } }
function t(int $n) {
  $h = new H; $o = new TS($h, $n);
  for ($r = 0; $r < 3; $r++) {
    H::$s = "s" . $n; echo H::$s . $o, "\n";
    H::$m = "m" . $n; echo H::$m . $o, "\n";
    H::$a[0] = "a" . $n; echo H::$a[0] . $o, "\n";
    $h->p = "p" . $n; echo $h->p . $o, "\n";
    H::$s = "s" . $n; var_dump(H::$s == $o);
    H::$s = "s" . $n; H::$s .= $o; echo H::$s, "\n";
    $h->p = "p" . $n; $h->p .= $o; echo $h->p, "\n";
  }
}
t(1);
"#;
    let expected = "s1T\nm1T\na1T\np1T\nbool(false)\ns1T\np1T\ns1T\nm1T\na1T\np1T\nbool(false)\ns1T\np1T\ns1T\nm1T\na1T\np1T\nbool(false)\ns1T\np1T\n";
    for out in [compile_and_run_with_heap_debug(source), without_ir_opt(|| compile_and_run_with_heap_debug(source))] {
        assert!(out.success, "{}", out.stderr);
        assert_eq!(out.stdout, expected);
        assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
    }
}

/// A compound target's computed index or receiver is read before a right-hand side that PHP
/// settles first, while a plain variable index stays a late read.
#[test]
fn test_compound_target_computed_operands_are_read_before_the_right_operand() {
    let out = compile_and_run_with_heap_debug(r#"<?php
function f() { global $k; $k = 1; return 1; }
class VM {
    public $st = [1, 2, 3]; public $sp = 2; public $arr = [5, 6, 7]; public $k = 0;
    function pop() { return $this->st[$this->sp--]; }
    function add() { $this->st[$this->sp - 1] += $this->pop(); }
}
class O { public static $sa = [1, 2, 3]; public static $sk = 0; }
$k = 0; $a = [10, 20];
$a[$k + 0] += f(); echo json_encode($a), "\n";
$vm = new VM; $vm->add(); echo json_encode($vm->st), "\n";
$s = "ab"; $parts = ["a" => "x", "b" => "y"];
$parts[$s[0]] .= ($s = strrev($s)); echo json_encode($parts), "\n";
$i = 0; $v = [5, 5]; $v[$i * 1] += ++$i; echo json_encode($v), "\n";
$k = 0; $o = new VM; $o->arr[$k + 1] += f(); echo json_encode($o->arr), "\n";
$k = 0; O::$sa[$k * 1] += f(); echo json_encode(O::$sa), "\n";
$k = 0; $m = [[1, 2], [3, 4]]; $m[$k + 0][$k + 0] += f(); echo json_encode($m), "\n";
$k = 0; $objs = [new VM, new VM]; $objs[$k + 0]->k += f(); echo $objs[0]->k, $objs[1]->k, "\n";
$k = 0; $c = [10, 20]; $c[$k] += f(); echo json_encode($c), "\n";
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "[11,20]\n[1,5,3]\n{\"a\":\"xba\",\"b\":\"y\"}\n[6,5]\n[5,7,7]\n[2,2,3]\n\
[[2,2],[3,4]]\n10\n[10,21]\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The computed target operands keep PHP's order with IR optimization disabled too.
#[test]
fn test_compound_target_computed_operands_are_read_before_the_right_operand_no_ir_opt() {
    without_ir_opt(test_compound_target_computed_operands_are_read_before_the_right_operand);
}
