//! Purpose:
//! Heap ownership of `file_put_contents()` data that reaches the writer boxed.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - `$data` is `mixed`, so a `string|false` or `__toString` value is cast to a string copy at
//!   the call, which must be released once written; a symfony worker writes its cache, sessions
//!   and logs this way on every request.

use crate::support::compile_and_run_with_heap_debug;

/// A boxed string, a nested `file_get_contents()`, a stringable object and a boxed int are
/// written by every call and nothing stays allocated.
#[test]
fn file_put_contents_releases_the_string_cast_from_boxed_data() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
class Name { function __toString(): string { return str_repeat('n', 3); } }
function boxed(int $i): string|false { return $i < 0 ? false : str_repeat('a', 4); }
function value(int $i): mixed { return $i % 2 ? new Name() : $i; }
for ($i = 0; $i < 10; $i++) {
    $data = boxed($i);
    echo file_put_contents('to.txt', $data);
    echo file_put_contents('to.txt', file_get_contents('to.txt'), FILE_APPEND);
    $mixed = value($i);
    echo file_put_contents('to.txt', $mixed);
    echo @file_put_contents('missing/to.txt', $data) === false ? '!' : '?';
}
echo "\n", file_get_contents('to.txt');
"#,
    );
    assert!(out.success, "stdout={} stderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, format!("{}\nnnn", "441!443!".repeat(5)));
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
