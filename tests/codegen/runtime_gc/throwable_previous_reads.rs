//! Purpose:
//! Heap-debug regression coverage for reading a Throwable's chained previous exceptions.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime runtime_gc::throwable_previous_reads`.
//!
//! Key details:
//! - `Throwable::getPrevious()` boxes a raw previous-object slot; the boxing retains the
//!   previous exception once. The raw object path must not retain it again before boxing or
//!   every read leaks one previous-exception reference (and its trace graph).
//! - Symfony's `FlattenException::createFromThrowable()` reads `getPrevious()` on the caught
//!   exception, so this leak surfaced as one retained exception graph per 404 request.

use crate::support::compile_and_run_with_heap_debug;

/// Verifies repeated previous-chain reads release the raw previous object through its box.
#[test]
fn test_throwable_previous_reads_release_raw_previous_objects() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class OuterPrevious extends RuntimeException {}
class InnerPrevious extends LogicException {}
function throwPreviousChain(int $i): void {
    $inner = new InnerPrevious('inner ' . $i);
    $middle = new InvalidArgumentException('middle', 0, $inner);
    throw new OuterPrevious('outer ' . $i, 0, $middle);
}
for ($i = 0; $i < 40; $i++) {
    try {
        throwPreviousChain($i);
    } catch (Throwable $e) {
        $prev = $e->getPrevious();
        if ($prev === null || $prev->getPrevious() === null || $prev->getPrevious()->getPrevious() !== null) {
            echo "bad chain\n";
        }
        $middle = $prev;
        $inner = $middle->getPrevious();
        if ($inner === null || $inner->getMessage() !== 'inner ' . $i) {
            echo "bad message\n";
        }
        unset($prev, $middle, $inner);
    }
}
echo "done\n";
"#);
    assert!(out.success, "stdout={} stderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "done\n", "{}", out.stderr);
    assert!(
        out.stderr.contains("HEAP DEBUG: leak summary: clean"),
        "{}",
        out.stderr
    );
}
