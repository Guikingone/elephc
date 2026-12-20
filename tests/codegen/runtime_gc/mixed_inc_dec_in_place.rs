//! Purpose:
//! Exercises the unique-cell in-place fast path for boxed `++`/`--` and its COW fallback.
//!
//! Called from:
//! - The codegen integration suite through `runtime_gc`.
//!
//! Key details:
//! - A copied cell has refcount 2 and must keep the copy unchanged.
//! - Overflowing int increments promote to float through the generic path.
//! - Heap poisoning verifies the in-place result retains exactly one owner.

use crate::support::compile_and_run_with_heap_debug;

/// Unique int cells update in place; aliases, post/pre forms and overflow stay PHP-exact.
#[test]
fn test_mixed_inc_dec_in_place_and_cow_fallback() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
$i = 5;
$a = $i;
$i++;
echo $i, '|', $a, '|';
$j = $i++;
echo $i, '|', $j, '|';
$k = ++$i;
echo $i, '|', $k, '|';
$m = PHP_INT_MAX;
$m++;
echo gettype($m), ':', $m, '|';
$n = PHP_INT_MIN;
$n--;
echo gettype($n), ':', $n, '|';
$f = 1.5;
$f++;
echo gettype($f), ':', $f, '|';
$s = 'az';
$s++;
echo $s, '|';
$r = 10;
$q = &$r;
$r++;
echo $r, '|', $q, '|';
$seen = 0;
$inc = function() use (&$seen): void { ++$seen; };
$inc(); $inc(); $inc();
echo $seen, '|';
$null = null;
$null--;
echo $null === null ? 'n' : 'x', '|';
--$null;
echo $null === null ? 'n' : 'x', '|';
$null++;
echo $null, '|';
$bound = $argc + 99;
$sum = 0;
for ($x = 1; $x <= $bound; $x++) { $sum += $x; }
echo $sum, "\n";
"#,
    );
    assert!(out.success, "program crashed: {}", out.stderr);
    assert_eq!(
        out.stdout,
        "6|5|7|6|8|8|double:9.2233720368548E+18|double:-9.2233720368548E+18|double:2.5|ba|11|11|3|n|n|1|5050\n"
    );
    assert!(
        out.stderr.contains("Decrement on type null has no effect"),
        "{}",
        out.stderr
    );
    assert!(
        out.stderr.contains("HEAP DEBUG: leak summary: clean"),
        "{}",
        out.stderr
    );
}

/// Canonical null, boolean and small-integer boxes stay immutable through aliases, references,
/// object properties and deep release cleanup, with heap-debug balance intact.
#[test]
fn test_canonical_scalar_mixed_boxes_survive_aliases_and_deep_cleanup() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
class CanonicalBoxHolder {
    public mixed $null = null;
    public mixed $flag = true;
    public mixed $count = 42;
    public mixed $edge = -16;
    public mixed $outer = 255;
    public mixed $heap = 256;
}
$holder = new CanonicalBoxHolder();
$holder->flag = false;
$holder->count++;
$values = [null, true, false, 0, 1, -16, 255, 256, 300];
$values['null'] = null;
$values['bool'] = true;
$values['int'] = 17;
$copy = $values;
$alias =& $values['int'];
$alias += 5;
$before = $copy['int'];
$copy['int']++;
$next = $values['int']++;
echo implode('|', $values), ':', $before, ':', $copy['int'], ':',
    ($holder->null === null ? 'null' : 'bad'), ':',
    ($holder->flag === false ? 'false' : 'bad'), ':',
    $holder->count, ':', $holder->edge, ':', $holder->outer, ':', $holder->heap, "\n";
unset($values, $copy, $alias, $holder);
$flag = $argc > 0;
$small = $argc + 10;
$alias2 =& $small;
$alias2++;
echo ($flag ? 't' : 'f'), ':', $small, "\n";
"#,
    );
    assert!(out.success, "program crashed: {}", out.stderr);
    assert_eq!(
        out.stdout,
        "|1||0|1|-16|255|256|300||1|23:17:18:null:false:43:-16:255:256\nt:12\n"
    );
    assert!(
        out.stderr.contains("HEAP DEBUG: leak summary: clean"),
        "{}",
        out.stderr
    );
}

/// Null boxes stay unique and mutable across array autovivification, so an append into one
/// variable cannot rewrite the shared null cell observed by later variables.
#[test]
fn test_null_boxes_stay_unique_across_array_autovivification() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
$first = null;
$first[] = 'one';
$second = null;
$second['nested'][] = 'two';
$third = null;
echo json_encode($first), '|', json_encode($second), '|',
    ($third === null ? 'null' : 'poisoned'), "\n";
$fourth = null;
$fourth[] = 'four';
echo json_encode($first), '|', json_encode($fourth), "\n";
"#,
    );
    assert!(out.success, "program crashed: {}", out.stderr);
    assert_eq!(
        out.stdout,
        "[\"one\"]|{\"nested\":[\"two\"]}|null\n[\"one\"]|[\"four\"]\n"
    );
    assert!(
        out.stderr.contains("HEAP DEBUG: leak summary: clean"),
        "{}",
        out.stderr
    );
}
