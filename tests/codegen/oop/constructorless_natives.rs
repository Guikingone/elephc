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
class SMH extends SplMinHeap {} class SPQ extends SplPriorityQueue {}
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
run($argc > 0 ? ['SAO', 'SAI', 'SOS', 'SplQueue', 'SMH', 'SPQ'] : []);
$f = mk($argc > 0 ? 'SplFixedArray' : ''); echo $f->getSize(), count($f), "\n";
foreach (['SplQueue', 'SplStack', 'SplMaxHeap', 'RecursiveArrayIterator'] as $c) {
    echo get_class($o = mk($c)), count($o), ' ';
}
echo mk('MultipleIterator')->countIterators();
$s = mk($argc > 0 ? 'SplStack' : ''); $s[] = 1; $s->push(2); foreach ($s as $v) { echo ' ', $v; }
"#;
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "{}", out.stderr);
    let line = "2{\"0\":5,\"k\":\"v\"} 0a=1 014 234 01 0b\n";
    assert_eq!(
        out.stdout,
        format!("{line}{line}00\nSplQueue0 SplStack0 SplMaxHeap0 RecursiveArrayIterator0 0 2 1")
    );
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// An exception starts with its class's defaults, and a date object restored by `__unserialize()`
/// (what `VarExporter` does with such a prototype) works.
#[test]
fn exceptions_and_restored_dates_without_their_constructor() {
    let out = compile_and_run(
        r#"<?php
class SDT extends DateTime {}
function mk(string $c) { return (new ReflectionClass($c))->newInstanceWithoutConstructor(); }
$e = mk($argc > 0 ? 'LogicException' : '');
var_dump($e->getMessage(), $e->getCode(), $e->getPrevious());
foreach (['DateTime', 'SDT'] as $c) {
    $d = mk($c);
    $d->__unserialize(['date' => '2020-01-02 03:04:05.000000', 'timezone_type' => 3, 'timezone' => 'UTC']);
    echo get_class($d), ' ', $d->format('c'), "\n";
}
"#,
    );
    assert_eq!(
        out,
        "string(0) \"\"\nint(0)\nNULL\nDateTime 2020-01-02T03:04:05+00:00\nSDT 2020-01-02T03:04:05+00:00\n"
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

/// `new $class()` on a list class allocates the list's own storage and starts in the class's
/// direction. It used to take the declared-property layout and faulted on the first push.
#[test]
fn spl_lists_named_at_run_time_have_their_storage() {
    let out = compile_and_run(
        r#"<?php
function mk(string $c, mixed ...$args) { return new $c(...$args); }
foreach (['SplDoublyLinkedList', 'SplQueue', 'SplStack'] as $c) {
    $list = mk($c);
    $list[] = 3; $list->push(4);
    echo count($list);
    foreach ($list as $value) { echo $value; }
    echo ' ';
}
"#,
    );
    assert_eq!(out, "234 234 243 ");
}
