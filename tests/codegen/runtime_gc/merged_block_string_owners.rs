//! Purpose:
//! Heap-debug regression coverage for string values that cross a merge block and are then
//! retained into a boxed `Mixed` temporary.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime runtime_gc::merged_block_string_owners`.
//!
//! Key details:
//! - A ternary whose union result boxes a string branch (for example `is_int($name) ?
//!   $resolver::class : $name` as an array key) merges the `::class` branch through a block
//!   parameter. Codegen normalizes that block parameter to one owned heap string, and the
//!   retaining `MixedBox` must release that normalized owner after copying it.
//! - Before the fix this leaked one class-name string per execution of the `::class` branch, the
//!   shape that leaked every Symfony controller-resolution request.

use crate::support::compile_and_run_with_heap_debug;

/// Verifies union-typed class-name merges release the normalized block-parameter owner.
#[test]
fn test_union_ternary_class_name_merge_releases_owned_block_string() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class MergeResolverA { public function m(): void {} }
class MergeResolverB { public function m(): void {} }
function mergeResolverKey(int|string $name, mixed $resolver): void {
    $disabled = [];
    if (isset($disabled[is_int($name) ? $resolver::class : $name])) {
        echo 'unexpected';
    }
}
$resolver = $argc > 5 ? new MergeResolverA() : new MergeResolverB();
for ($i = 0; $i < 25; $i++) {
    mergeResolverKey($i, $resolver);
    mergeResolverKey('name' . $i, $resolver);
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
