//! Purpose:
//! Regression tests for `crate::optimize::local_records`: a local record read and written only
//! through literal keys is replaced by one local per key, with PHP-identical results.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Each fixture runs with and without the EIR optimizer (the pass only runs with it), under
//!   heap debugging. Expected output comes from php.

use crate::support::*;

fn assert_both_modes(source: &str, expected: &str) {
    for out in [compile_and_run_with_heap_debug(source), without_ir_opt(|| compile_and_run_with_heap_debug(source))] {
        assert!(out.success, "{}", out.stderr);
        assert_eq!(out.stdout, expected);
        assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
    }
}

/// The API-payload loop: a fresh literal-key record per iteration, updated and summed.
#[test]
fn test_local_record_loop_matches_php() {
    assert_both_modes(r#"<?php
$sum = 0;
for ($r = 0; $r < 50; $r++) {
    $u = ["id" => $r, "name" => "user", "age" => 33, "score" => 17];
    $u["score"] = $u["score"] + $r % 5;
    $sum += $u["id"] + $u["age"] + $u["score"];
}
echo $sum, "\n";
"#, "3825\n");
}

/// Field swaps, numeric-string keys, a throwing reassignment, overflow, null fields, records
/// used as a whole, missing keys, call arguments, string increments and conditional records.
#[test]
fn test_local_record_edge_cases_match_php() {
    assert_both_modes(r#"<?php
function basic(int $n): int {
    $s = 0;
    for ($i = 0; $i < $n; $i++) {
        $p = ["x" => $i, "y" => $i * 2, "name" => "pt"];
        $p["x"] += 3;
        $p["y"] = $p["y"] - $p["x"];
        $p["name"] .= "!";
        $s += $p["x"] + $p["y"] + strlen($p["name"]);
    }
    return $s;
}
echo basic(10), "\n";
function swap(): string {
    $q = ["a" => 1, "b" => 2];
    $q = ["a" => $q["b"], "b" => $q["a"]];
    return $q["a"] . "," . $q["b"];
}
echo swap(), "\n";
function numeric_keys(): string {
    $t = ["0" => "zero", 1 => "one", "02" => "z2"];
    $t[0] .= "+";
    return $t[0] . $t["1"] . $t["02"];
}
echo numeric_keys(), "\n";
function throwing(): string {
    $r = ["a" => 1, "b" => 2];
    try {
        $r = ["a" => 10, "b" => intdiv(1, 0)];
    } catch (DivisionByZeroError $e) {
        return "caught " . $r["a"] . $r["b"];
    }
    return "no";
}
echo throwing(), "\n";
function overflow(): void {
    $o = ["v" => PHP_INT_MAX];
    $o["v"] += 1;
    var_dump($o["v"]);
    $o["v"] = null;
    var_dump($o["v"] ?? "dflt");
    var_dump(isset($o["v"]));
}
overflow();
function used_whole(): void {
    $w = ["a" => 1];
    $w["a"] = 2;
    var_dump($w);
}
used_whole();
function missing(): void {
    $m = ["a" => 1];
    echo $m["b"] ?? "none", "\n";
}
missing();
function by_arg(): void {
    $z = ["a" => [3, 1, 2]];
    $k = ["a" => "x"];
    echo strtoupper($k["a"]), "\n";
}
by_arg();
$top = ["id" => 5, "n" => "t"];
for ($i = 0; $i < 3; $i++) { $top["id"] += $i; }
echo $top["id"], $top["n"], "\n";
function str_inc(): void { $s = ["v" => "a"]; $s["v"]++; echo $s["v"], "\n"; }
str_inc();
function cond(bool $c): void { if ($c) { $u = ["a" => 1]; echo $u["a"], "\n"; } echo "end\n"; }
cond(true); cond(false);
"#, r#"120
2,1
zero+onez2
caught 12
float(9.223372036854776E+18)
string(4) "dflt"
bool(false)
array(1) {
  ["a"]=>
  int(2)
}
none
X
8t
b
1
end
end
"#);
}

/// Review reproducers: a record shadowed inside a nested declaration, fields that change kind
/// or type across loop iterations, string offsets of a string field, comparisons between fields
/// of different types, and a catchable error thrown while writing a field.
#[test]
fn test_local_record_review_cases_match_php() {
    let cases: &[(&str, &str)] = &[
        (r#"<?php
$u = 1; echo $u, "\n";
$u = ["a" => 5];
echo $u["a"], "\n";
function g($c) {
    if ($c) { $u = ["a" => 1]; }
    echo $u["a"] ?? "unset", "\n";
}
g(true);
g(false);
"#, r#"1
5
1
unset
"#),
        (r#"<?php
function f(int $n) {
    $acc = ["total" => 0, "count" => 0];
    for ($k = 1; $k <= $n; $k++) {
        $acc["total"] += $k * 1.25;
        $acc["count"] += 1;
    }
    echo $acc["total"], " ", $acc["count"], "\n";
}
f(3);
"#, r#"7.5 3
"#),
        (r#"<?php
function f(int $r) {
    $u = ["i" => $r, "j" => 5];
    for ($k = 0; $k < 2; $k++) {
        $x = $u["i"]; var_dump($x);
        $u = ["i" => 7 * (PHP_INT_MAX + 1000003), "j" => 1];
    }
}
f(3);
"#, r#"int(3)
float(6.456360425799043E+19)
"#),
        (r#"<?php
function f(int $r) {
    $u = ["j" => 1.5, "q" => 1];
    for ($k = 0; $k < 2; $k++) {
        $x = $u["j"]; var_dump($x);
        $u["j"] = $r;
    }
    echo $u["j"] === 3 ? "same" : "notsame", " ", $u["j"], " ", $u["j"] / 2, " ", 7 % $u["j"], " ", $u["j"] . "", "\n";
    echo intdiv($r, 2), "\n";
}
f(3);
"#, r#"float(1.5)
int(3)
same 3 1.5 1 3
1
"#),
        (r#"<?php
function f(int $r) {
    $u = ["v" => $r, "k" => 1];
    while ($u["k"] < 3) { $u["v"] = $u["v"] . "x"; $u["k"] += 1; }
    echo $u["v"], "\n";
}
f(3);
"#, r#"3xx
"#),
        (r#"<?php
function f(int $n) {
    $u = ["i" => $n, "s" => "str"];
    for ($k = 0; $k < 2; $k++) {
        $x = $u["i"]; echo $x, "\n";
        $x = $u["s"]; echo $x, "\n";
    }
}
f(3);
"#, r#"3
str
3
str
"#),
        (r#"<?php
function f(int $r) {
    $u = ["s" => "s" . $r, "t" => "12" . $r];
    $u = ["t" => ($r ? $u["t"] : $u["t"]), "s" => "end" . $r];
    echo $u["t"], "\n";
}
f(3);
"#, r#"123
"#),
        (r#"<?php
function f(int $r) {
    $u = ["n" => $r, "f" => 1.0, "s" => "x", "z" => null, "b" => false];
    echo $u["n"] <=> $u["f"], "\n";
    echo $u["n"] <=> $u["s"], "\n";
}
f(3);
"#, r#"1
-1
"#),
        (r#"<?php
function f(int $r) {
    $u = ["s" => "bob", "n" => $r];
    echo $u["s"]["x"] ?? "d", "\n";
    echo $u["s"][5] ?? "e", "\n";
    echo isset($u["s"][1]) ? "set" : "unset", isset($u["n"][1]) ? "set" : "unset", "\n";
    echo empty($u["s"][9]) ? "empty" : "nonempty", "\n";
}
f(3);
"#, r#"d
e
setunset
empty
"#),
        (r#"<?php
function f(int $r) {
    $u = ["i" => $r, "j" => 7];
    try {
        $u["i"] = 5 % (PHP_INT_MAX * 2);
        echo "no\n";
    } catch (\DivisionByZeroError $e) { echo "DZ ", $u["i"], "\n"; }
    echo "after ", $u["j"], "\n";
}
f(3);
"#, r#"DZ 3
after 7
"#),
    ];
    for (source, expected) in cases {
        assert_both_modes(source, expected);
    }
}
