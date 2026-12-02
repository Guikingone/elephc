//! Purpose:
//! Checks `$s .= e` and `$s = $s . e1 . e2` lowered as in-place appends to the local's buffer.
//!
//! Called from:
//! - The string codegen integration tests.
//!
//! Key details:
//! - Every segment is evaluated before the first append, so a throwing segment leaves the
//!   destination untouched, as PHP's concat chain does before its assignment.
//! - Segments that read or capture the destination keep ordinary concat lowering: an earlier
//!   append of the chain may reallocate the buffer they borrowed.
//! - A string sharing the destination's buffer keeps its own bytes after the append.
//! - Expected outputs come from PHP 8.

use crate::support::*;

/// Append chains with calls, casts and conversions match PHP and release every owner.
#[test]
fn test_append_chain_segments_match_php() {
    let out = compile_and_run_with_heap_debug(r#"<?php
function boom(): string { throw new Exception("boom"); }
function f(): string {
    $s = "a";
    try { $s = $s . "b" . boom(); } catch (Exception $e) { echo "caught ", $e->getMessage(), "\n"; }
    try { $s .= strtoupper("q") . boom(); } catch (Exception $e) { echo "caught again\n"; }
    echo $s, "\n";
    $s = $s . "x" . $s;
    echo $s, "\n";
    $t = $s;
    $s .= "!" . strrev("yz");
    echo $t, " ", $s, "\n";
    $s = $s . (function () { return "C"; })() . 5 . 1.5 . true . null;
    echo $s, "\n";
    $g = fn() => $s;
    $s = $s . "-" . $g();
    echo $s, "\n";
    $h = function () use ($s) { return strlen($s); };
    $s = $s . "%" . $h();
    echo $s, "\n";
    return $s;
}
echo f(), "\n";
function p(string $p): string { $p .= "Z" . strlen($p); return $p; }
$orig = "abc";
echo p($orig), " ", $orig, "\n";
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "caught boom\ncaught again\na\naxa\naxa axa!zy\naxa!zyC51.51\n\
axa!zyC51.51-axa!zyC51.51\naxa!zyC51.51-axa!zyC51.51%25\naxa!zyC51.51-axa!zyC51.51%25\nabcZ3 abc\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Long append loops grow one buffer and produce PHP's bytes.
#[test]
fn test_append_chain_loops_build_php_strings() {
    let out = compile_and_run_with_heap_debug(r#"<?php
function build(int $n): string {
    $s = "";
    for ($i = 0; $i < $n; $i++) { $s .= "item " . $i . ","; }
    return $s;
}
function build2(int $n): string {
    $s = "";
    for ($i = 0; $i < $n; $i++) { $s = $s . "k" . $i . ";" . strtoupper("ab"); }
    return $s;
}
function build3(int $n): string {
    $s = "";
    for ($i = 0; $i < $n; $i++) { $s .= sprintf("%05d|", $i); }
    return $s;
}
$a = build(50000); $b = build2(50000); $c = build3(50000);
echo strlen($a), " ", md5($a), "\n", strlen($b), " ", md5($b), "\n", strlen($c), " ", md5($c), "\n";
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "538890 7702689d45565c8b38da3a578bb3268e\n\
438890 880cfa62987060dbdf8a9035795f4703\n300000 844fdaf077c788bc9e903f9caaaa5a51\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The append chains keep PHP's results with IR optimization disabled too.
#[test]
fn test_append_chain_segments_match_php_no_ir_opt() {
    without_ir_opt(test_append_chain_segments_match_php);
}
