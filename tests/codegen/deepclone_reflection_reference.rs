//! Purpose:
//! Regression tests for `ReflectionReference::fromArrayElement()` and `getId()`, the hard-reference
//! probe Symfony's DeepClone polyfill calls on every array element it copies.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Every expected output is `php -n` 8.5's own output for the same fixture.
//! - A reference only its array holds is "ignorable" and reads as a plain value (php's refcount-1
//!   rule), and a live `ReflectionReference` object is itself an owner of the reference.
//! - Fixtures run under heap debug and assert a clean heap, because the probe borrows its operands
//!   and the returned object holds a share of the reference cell.

use crate::support::*;

/// Runs `source` under heap debug, asserts success and a clean heap, and returns stdout.
fn run_clean(source: &str) -> String {
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "program failed: {}\n{}", out.stdout, out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
    out.stdout
}

/// php's own `ReflectionReference` oracle: local references, a copy of the array, ids, a missing
/// key, an unset source, a property reference cast to an array, a self-referential array, the
/// object keeping the reference alive, and a reference made through an array literal.
#[test]
fn test_reflection_reference_matches_the_php_oracle() {
    let out = run_clean(
        r#"<?php
$x = 1; $a = [&$x, 2]; var_dump(ReflectionReference::fromArrayElement($a, 0) !== null, ReflectionReference::fromArrayElement($a, 1) !== null);
unset($x); var_dump(ReflectionReference::fromArrayElement($a, 0) !== null);
$y = 1; $b = ['k' => &$y]; $c = $b; var_dump(ReflectionReference::fromArrayElement($c, 'k') !== null);
$i1 = ReflectionReference::fromArrayElement($b, 'k')->getId(); $i2 = ReflectionReference::fromArrayElement($c, 'k')->getId(); var_dump($i1 === $i2, strlen($i1));
$z = 1; $d = [&$z, &$z]; var_dump(ReflectionReference::fromArrayElement($d, 0)->getId() === ReflectionReference::fromArrayElement($d, 1)->getId());
unset($z); var_dump(ReflectionReference::fromArrayElement($d, 0) !== null);
$o = new stdClass; $o->p = 1; $r = &$o->p; $arr = (array) $o; var_dump(ReflectionReference::fromArrayElement($arr, 'p') !== null);
try { ReflectionReference::fromArrayElement($a, 9); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
$w = 1; $e1 = [&$w]; $keep = ReflectionReference::fromArrayElement($e1, 0); unset($w); var_dump(ReflectionReference::fromArrayElement($e1, 0) !== null);
unset($keep); var_dump(ReflectionReference::fromArrayElement($e1, 0) !== null);
$q = ['a' => 1]; $q2 = [&$q['a']]; var_dump(ReflectionReference::fromArrayElement($q, 'a') !== null, ReflectionReference::fromArrayElement($q2, 0) !== null);
"#,
    );
    assert_eq!(
        out,
        "bool(true)\nbool(false)\nbool(false)\nbool(true)\nbool(true)\nint(20)\nbool(true)\nbool(true)\nbool(true)\nReflectionException: Array key not found\nbool(true)\nbool(false)\nbool(true)\nbool(true)\n"
    );
}

/// A reference to the very array inspected is the one single-owner reference php does not ignore.
/// The cycle it makes is only reclaimed by php's cycle collector, so this fixture does not assert a
/// clean heap.
#[test]
fn test_reflection_reference_self_referential_array_is_a_reference() {
    let out = compile_and_run(
        r#"<?php
$s = []; $s[0] = &$s; var_dump(ReflectionReference::fromArrayElement($s, 0) !== null);
"#,
    );
    assert_eq!(out, "bool(true)\n");
}

/// Packed and associative storage, int and string keys, a numeric string that php looks up
/// literally, missing keys, ids, a global source, the `prepare()` loop shape, a cast object with
/// reference-bound declared and dynamic properties, and the object keeping its reference alive.
#[test]
fn test_reflection_reference_shapes_match_php() {
    let out = run_clean(
        r#"<?php
function show($label, $r) { echo $label, ': ', $r === null ? 'null' : 'ref', "\n"; }
$p = [10, 20, 30]; $pr = &$p[1];
show('p0', ReflectionReference::fromArrayElement($p, 0));
show('p1', ReflectionReference::fromArrayElement($p, 1));
try { ReflectionReference::fromArrayElement($p, '1'); } catch (ReflectionException $e) { echo 'p"1": ', $e->getMessage(), "\n"; }
unset($pr);
show('p1 after unset', ReflectionReference::fromArrayElement($p, 1));
$a = 5; $b = 6;
$h = ['k' => &$a, 7 => &$b, 'plain' => 1];
show('h k', ReflectionReference::fromArrayElement($h, 'k'));
show('h 7', ReflectionReference::fromArrayElement($h, 7));
try { ReflectionReference::fromArrayElement($h, '7'); } catch (ReflectionException $e) { echo 'h "7": ', $e->getMessage(), "\n"; }
show('h plain', ReflectionReference::fromArrayElement($h, 'plain'));
foreach ([[$p, 5], [$p, 'x'], [$h, 'nope'], [$h, 8], [[], 0]] as [$arr, $k]) {
    try { ReflectionReference::fromArrayElement($arr, $k); echo "no throw\n"; }
    catch (ReflectionException $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
$i1 = ReflectionReference::fromArrayElement($h, 'k')->getId();
$i2 = ReflectionReference::fromArrayElement($h, 7)->getId();
$c = $h;
$i3 = ReflectionReference::fromArrayElement($c, 'k')->getId();
var_dump(strlen($i1), $i1 === $i3, $i1 === $i2);
$same = 1; $pair = [&$same, 'x' => &$same];
var_dump(ReflectionReference::fromArrayElement($pair, 0)->getId() === ReflectionReference::fromArrayElement($pair, 'x')->getId());
$gv = 3; $g = [&$GLOBALS['gv']];
show('global', ReflectionReference::fromArrayElement($g, 0));
$m = 1; $n = 2;
$values = ['x' => &$m, 'y' => 'plain', 'z' => &$n];
foreach ($values as $k => $value) {
    echo $k, ': ', null !== ReflectionReference::fromArrayElement($values, $k) ? 'ref' : 'plain', "\n";
}
foreach ($values as $k => $value) {
    if (null !== ReflectionReference::fromArrayElement($values, $k)) { $values[$k] = &$value; unset($value); }
}
$m = 100;
echo json_encode($values), "\n";
unset($m, $n);
foreach ($values as $k => $value) { show($k, ReflectionReference::fromArrayElement($values, $k)); }
#[AllowDynamicProperties] class P { public $d = 1; private $priv = 2; }
$o = new P; $o->dyn = 3; $rdyn = &$o->dyn;
$arr = (array) $o;
foreach (array_keys($arr) as $k) { echo json_encode($k), ': ', null !== ReflectionReference::fromArrayElement($arr, $k) ? 'ref' : 'plain', "\n"; }
$q = ['a' => 1]; $q2 = [&$q['a']];
show('q', ReflectionReference::fromArrayElement($q, 'a'));
show('q2', ReflectionReference::fromArrayElement($q2, 0));
$w = 1; $e1 = [&$w]; $keep = ReflectionReference::fromArrayElement($e1, 0); unset($w);
show('kept', ReflectionReference::fromArrayElement($e1, 0));
unset($keep);
show('released', ReflectionReference::fromArrayElement($e1, 0));
"#,
    );
    assert_eq!(
        out,
        r#"p0: null
p1: ref
p"1": Array key not found
p1 after unset: null
h k: ref
h 7: ref
h "7": Array key not found
h plain: null
ReflectionException: Array key not found
ReflectionException: Array key not found
ReflectionException: Array key not found
ReflectionException: Array key not found
ReflectionException: Array key not found
int(20)
bool(true)
bool(false)
bool(true)
global: ref
x: ref
y: plain
z: ref
{"x":1,"y":"plain","z":2}
x: null
y: null
z: null
"d": plain
"\u0000P\u0000priv": plain
"dyn": ref
q: ref
q2: ref
kept: ref
released: null
"#
    );
}

/// Many references and many live reflection objects, created and dropped in a loop, leave no
/// block behind and no stale ownership: after every object and source is gone the elements read
/// as plain values again.
#[test]
fn test_reflection_reference_objects_release_their_share() {
    let out = run_clean(
        r#"<?php
$total = 0;
for ($i = 0; $i < 50; $i++) {
    $v = $i; $arr = [&$v, 'k' => &$v, 3 => "s"];
    $a = ReflectionReference::fromArrayElement($arr, 0);
    $b = ReflectionReference::fromArrayElement($arr, 'k');
    $total += ($a->getId() === $b->getId()) ? 1 : 0;
    unset($v);
    $total += ReflectionReference::fromArrayElement($arr, 0) !== null ? 1 : 0;
    unset($a, $b);
    $total += ReflectionReference::fromArrayElement($arr, 0) === null ? 1 : 0;
    $one = [&$v];
    $keep = ReflectionReference::fromArrayElement($one, 0);
}
echo $total, "\n";
"#,
    );
    // Per round: the two ids match (1) and the shared reference stays live after `unset($v)` (1);
    // the third probe stays non-null because two elements still hold the reference (0).
    assert_eq!(out, "100\n");
}
