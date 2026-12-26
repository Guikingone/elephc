//! Purpose:
//! `ReflectionClass::newInstanceWithoutConstructor()` on native classes named at run time.
//!
//! Called from:
//! - `cargo test --test codegen_tests_oop constructorless_natives`.
//!
//! Key details:
//! - Symfony's `VarExporter` and the `deepclone` polyfill build such prototypes for any class.
//! - Expected texts come from php 8.5.

use crate::support::*;

/// Every native container works like an empty one, directly and through a user subclass, and
/// the objects are released.
#[test]
fn native_containers_start_empty_without_their_constructor() {
    let source = r#"<?php
class SAO extends ArrayObject {} class SAI extends ArrayIterator {} class SOS extends SplObjectStorage {}
class SDL extends SplDoublyLinkedList {} class SMH extends SplMinHeap {} class SPQ extends SplPriorityQueue {}
function mk(string $c) { return (new ReflectionClass($c))->newInstanceWithoutConstructor(); }
function run(array $names): void {
    [$ao, $ai, $sos, $dll, $heap, $pq] = array_map('mk', $names);
    $ao[] = 5; $ao['k'] = 'v'; echo count($ao), json_encode($ao->getArrayCopy());
    echo ' ', count($ai); $ai['a'] = 1; foreach ($ai as $k => $v) { echo "$k=$v"; }
    $x = new stdClass; echo ' ', count($sos); $sos[$x] = 4; echo count($sos), $sos[$x];
    $dll[] = 3; $dll->push(4); echo ' ', count($dll); foreach ($dll as $v) { echo $v; }
    echo ' ', count($heap); $heap->insert(3); $heap->insert(1); echo $heap->extract();
    echo ' ', count($pq); $pq->insert('a', 1); $pq->insert('b', 2); echo $pq->extract(), "\n";
}
run($argc > 0 ? ['ArrayObject', 'ArrayIterator', 'SplObjectStorage', 'SplDoublyLinkedList', 'SplMinHeap', 'SplPriorityQueue'] : []);
run($argc > 0 ? ['SAO', 'SAI', 'SOS', 'SDL', 'SMH', 'SPQ'] : []);
$f = mk($argc > 0 ? 'SplFixedArray' : ''); echo $f->getSize(), count($f), "\n";
foreach (['SplQueue', 'SplStack', 'SplMaxHeap', 'RecursiveArrayIterator'] as $c) {
    echo get_class($o = mk($c)), count($o), ' ';
}
echo mk('MultipleIterator')->countIterators();
"#;
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "{}", out.stderr);
    let line = "2{\"0\":5,\"k\":\"v\"} 0a=1 014 234 01 0b\n";
    assert_eq!(
        out.stdout,
        format!("{line}{line}00\nSplQueue0 SplStack0 SplMaxHeap0 RecursiveArrayIterator0 0")
    );
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Exceptions know where they were created; date objects refuse to work until initialized.
#[test]
fn exceptions_and_dates_without_their_constructor() {
    let out = compile_and_run(
        r#"<?php
class SDT extends DateTimeImmutable {}
function mk(string $c) { return (new ReflectionClass($c))->newInstanceWithoutConstructor(); }
$e = mk($argc > 0 ? 'LogicException' : '');
var_dump($e->getMessage(), $e->getCode(), $e->getLine(), $e->getFile() === __FILE__, $e->getPrevious());
foreach (['DateTime', 'SDT', 'DateTimeZone', 'DateInterval'] as $c) {
    $o = mk($c);
    try { echo $o instanceof DateTimeZone ? $o->getName() : $o->format('Y'); } catch (Error $x) { echo get_class($x), ': ', $x->getMessage(), "\n"; }
}
$d = mk($argc > 0 ? 'DateTime' : '');
$d->__unserialize(['date' => '2020-01-02 03:04:05.000000', 'timezone_type' => 3, 'timezone' => 'UTC']);
echo $d->format('c');
"#,
    );
    let refusal = |class: &str| {
        format!("DateObjectError: Object of type {class} has not been correctly initialized by calling parent::__construct() in its constructor\n")
    };
    assert_eq!(
        out,
        format!(
            "string(0) \"\"\nint(0)\nint(3)\nbool(true)\nNULL\n{}{}{}{}2020-01-02T03:04:05+00:00",
            refusal("DateTime"),
            refusal("SDT (inheriting DateTimeImmutable)"),
            refusal("DateTimeZone"),
            refusal("DateInterval")
        )
    );
}

/// Final internal classes, abstract classes, interfaces and unknown names give php's errors.
#[test]
fn classes_php_never_builds_without_a_constructor() {
    let out = compile_and_run(
        r#"<?php
function mk(string $c): void {
    try { echo get_class((new ReflectionClass($c))->newInstanceWithoutConstructor()), "\n"; }
    catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
foreach (['Generator', 'WeakMap', 'WeakReference', 'Random\Randomizer', 'ArrayAccess', 'SplHeap', 'Nope'] as $c) { mk($c); }
"#,
    );
    let last = |class: &str| {
        format!("ReflectionException: Class {class} is an internal class marked as final that cannot be instantiated without invoking its constructor\n")
    };
    assert_eq!(
        out,
        format!(
            "{}{}{}{}Error: Cannot instantiate interface ArrayAccess\nError: Cannot instantiate abstract class SplHeap\nReflectionException: Class \"Nope\" does not exist\n",
            last("Generator"), last("WeakMap"), last("WeakReference"), last("Random\\Randomizer")
        )
    );
}
