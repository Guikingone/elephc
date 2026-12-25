//! Purpose:
//! Heap ownership of the file writers: `file_put_contents()` data that reaches the writer boxed,
//! and the source bytes `copy()` reads.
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

/// `copy()` reads the source into the heap and releases it once written; an empty source is
/// copied, and a source that cannot be read answers false without creating or truncating the
/// destination.
#[test]
fn copy_releases_the_source_it_read() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
file_put_contents('from.txt', 'xyz');
for ($i = 0; $i < 10; $i++) {
    echo copy('from.txt', 'to.txt') ? 1 : 0;
    echo @copy('missing.txt', 'none.txt') ? 1 : 0;
}
echo "\n", file_get_contents('to.txt'), @copy('missing.txt', 'to.txt') ? 1 : 0;
echo file_get_contents('to.txt'), file_exists('none.txt') ? 1 : 0;
file_put_contents('empty.txt', '');
echo copy('empty.txt', 'to.txt') ? 1 : 0, filesize('to.txt');
"#,
    );
    assert!(out.success, "stdout={} stderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, format!("{}\nxyz0xyz010", "10".repeat(10)));
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// A `string|false` argument is cast at the call by several writers and string functions; none of
/// them keeps the cast (`file_put_contents()` did, once its `$data` became `mixed`).
#[test]
fn string_or_false_arguments_of_string_builtins_bundle() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
function boxed(int $i): string|false { return $i < 0 ? false : str_repeat('a', 4); }
$h = fopen('out.txt', 'w');
for ($i = 0; $i < 10; $i++) {
    $s = boxed($i);
    fwrite($h, $s);
    fputs($h, $s);
    header($s);
    setcookie('a', $s);
    setrawcookie('b', $s);
    $r = str_replace($s, 'b', 'aaaaaaaa');
    $r = str_replace('a', $s, $s);
    $r = str_pad($s, 9);
    $r = trim($s);
    $r = strtoupper($s);
    $r = implode($s, ['x', 'y']);
    $r = explode($s, 'xaaaay');
    file_exists($s);
    @mkdir($s);
    @rmdir($s);
    @touch($s);
    @chmod($s, 0644);
    realpath($s);
    @rename($s, $s . 'x');
    @unlink($s . 'x');
    @fopen($s, 'r');
    @file_get_contents($s);
    echo $s;
    print $s;
}
echo "\n", filesize('out.txt');
"#,
    );
    assert!(out.success, "stdout={} stderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, format!("{}\n80", "a".repeat(80)));
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
