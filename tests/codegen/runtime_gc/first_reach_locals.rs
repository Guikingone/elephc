//! Purpose:
//! Verifies that a local PHP creates implicitly on its first read-modify-write keeps what earlier
//! loop iterations stored, and that a generator's auto keys stay intact while PHP code holds them.
//!
//! Called from:
//! - The runtime/GC codegen integration suite.
//!
//! Key details:
//! - `$a[] = ...`, `$a[$k] = ...`, `$s .= ...`, `+=` and `*=` on a local first mentioned inside
//!   a `for`, `while`, `do-while` or `foreach` body (function and top-level scope, nested loops,
//!   objects as elements, element unsets) run their implicit initialization only once.
//! - Generator auto keys bound by `foreach`, held across `next()` and mixed with explicit keys
//!   keep PHP's values; both optimizer modes, clean heap.

use crate::support::*;

/// Runs  in both optimizer modes and compares stdout with PHP's output.
fn assert_matches_php(source: &str, expected: &str) {
    for off in [false, true] {
        let run = || {
            let out = compile_and_run_with_heap_debug(source);
            assert!(out.success, "{}", out.stderr);
            assert_eq!(out.stdout, expected, "{}", out.stderr);
            assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
        };
        if off { without_ir_opt(run); } else { run(); }
    }
}

/// Implicitly created locals accumulate across loop iterations.
#[test]
fn test_first_reach_locals_accumulate_across_loop_iterations() {
    assert_matches_php(r#"<?php
function f1() { for ($i = 0; $i < 3; $i++) { $r[] = $i; } return $r; }
function f2() { foreach (["a", "b", "a"] as $w) { $c[$w] = 1; } return $c; }
function f4() { $i = 0; while ($i < 3) { $s .= "x$i"; $i++; } return $s; }
function f5() { for ($i = 0; $i < 3; $i++) { $t += $i; } return $t; }
function f6() { for ($i = 0; $i < 3; $i++) { $f += 0.5; } return $f; }
function f7() { do { $d[] = 1; } while (count($d) < 3); return $d; }
function f8($n) { for ($i = 0; $i < $n; $i++) { $z[] = $i; } return isset($z) ? count($z) : -1; }
function f10() { for ($i = 0; $i < 3; $i++) { $m[$i] = $i * $i; unset($m[0]); } return $m; }
function f12() { for ($i = 0; $i < 2; $i++) { $o[] = new ArrayObject([$i]); } return count($o); }
function f13() { $k = 0; foreach ([1, 2, 3] as $v) { $acc .= $v; $k++; } return [$acc, $k]; }
function f14() { for ($i = 0; $i < 3; $i++) { $w *= 2; } return $w; }
function f15() { for ($i = 0; $i < 3; $i++) { $h["n"] = ($h["n"] ?? 0) + 1; } return $h; }
var_dump(f1(), f2(), f4(), f5(), f6(), f7(), f8(3), f10(), f12(), f13(), f14(), f15());
for ($i = 0; $i < 3; $i++) { $top[] = $i; $topc .= "y"; $topn += 2; }
var_dump($top, $topc, $topn);
for ($r = 0; $r < 2; $r++) { for ($i = 0; $i < 2; $i++) { $inner[] = "$r$i"; } }
var_dump($inner);
"#, r#"array(3) {
  [0]=>
  int(0)
  [1]=>
  int(1)
  [2]=>
  int(2)
}
array(2) {
  ["a"]=>
  int(1)
  ["b"]=>
  int(1)
}
string(6) "x0x1x2"
int(3)
float(1.5)
array(3) {
  [0]=>
  int(1)
  [1]=>
  int(1)
  [2]=>
  int(1)
}
int(3)
array(2) {
  [1]=>
  int(1)
  [2]=>
  int(4)
}
int(2)
array(2) {
  [0]=>
  string(3) "123"
  [1]=>
  int(3)
}
int(0)
array(1) {
  ["n"]=>
  int(3)
}
array(3) {
  [0]=>
  int(0)
  [1]=>
  int(1)
  [2]=>
  int(2)
}
string(3) "yyy"
int(6)
array(4) {
  [0]=>
  string(2) "00"
  [1]=>
  string(2) "01"
  [2]=>
  string(2) "10"
  [3]=>
  string(2) "11"
}
"#);
}


/// The undefined root of a nested write inside a loop is created once, so every iteration's row
/// survives (`$g[$k][] = $v`, `$m[$k][$j] = $v`, string and integer outer keys).
#[test]
fn test_first_reach_nested_write_roots_accumulate_across_loop_iterations() {
    assert_matches_php(r#"<?php
function g1() { for ($i = 0; $i < 5; $i++) { $g[$i % 2][] = $i; } echo json_encode($g), "\n"; }
function g2() { foreach (["b" => 2, "a" => 1, "c" => 3] as $k => $v) { $m[$v % 2][$k] = $v; } echo json_encode($m), "\n"; }
function g3() { for ($i = 0; $i < 3; $i++) { $t["x"][$i] = $i * 2; } echo json_encode($t), "\n"; }
g1(); g2(); g3();
for ($i = 0; $i < 4; $i++) { $top[$i % 2]["n"] = $i; }
echo json_encode($top), "\n";
for ($i = 0; $i < 3; $i++) { $app[$i][] = "v$i"; $app[$i][] = "w$i"; }
echo json_encode($app), "\n";
for ($i = 0; $i < 3; $i++) { $q["k"][] = $i; }
echo json_encode($q), "\n";
"#, r#"[[0,2,4],[1,3]]
[{"b":2},{"a":1,"c":3}]
{"x":[0,2,4]}
[{"n":2},{"n":3}]
[["v0","w0"],["v1","w1"],["v2","w2"]]
{"k":[0,1,2]}
"#);
}

/// Generator auto keys keep PHP's values while the program holds earlier ones.
#[test]
fn test_generator_auto_keys_survive_in_place_key_reuse() {
    assert_matches_php(r#"<?php
function gen(int $n) { for ($i = 0; $i < $n; $i++) { yield $i * 10; } }
function keep() { foreach (gen(4) as $k => $v) { $keys[] = $k; $last = $k; } return [$keys, $last]; }
var_dump(keep());
$g = gen(3); $held = $g->key(); $g->next(); $held2 = $g->key(); $g->next(); var_dump($held, $held2, $g->key());
function mixk() { yield 5 => "a"; yield "b"; yield "s" => "c"; yield "d"; }
foreach (mixk() as $k => $v) { echo "$k=$v "; } echo "\n";
"#, r#"array(2) {
  [0]=>
  array(4) {
    [0]=>
    int(0)
    [1]=>
    int(1)
    [2]=>
    int(2)
    [3]=>
    int(3)
  }
  [1]=>
  int(3)
}
int(0)
int(1)
int(2)
5=a 6=b s=c 7=d 
"#);
}
