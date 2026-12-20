//! Purpose:
//! End-to-end parity tests for the per-thread compiled-pattern cache and the PCRE2 JIT match
//! path behind `preg_*`.
//!
//! Called from:
//! - `cargo test --test codegen_tests_ext preg_jit_cache::` through the PCRE test module.
//!
//! Key details:
//! - Every expected output is `php -n`'s for the same fixture (`tests/fixtures/preg_jit/`).
//! - The cache fixture builds 6000 distinct patterns (past the 4096-entry bound) and then reuses
//!   the first and last ones, so LRU eviction and re-compilation both run.
//! - The locale fixture proves the LC_CTYPE identity is part of the cache key; it prints `SKIP`
//!   where the host has no Latin-1 locale.

use crate::support::*;

/// Hosts, routes, global matches, php's error codes, flags and eviction match php exactly.
#[test]
fn test_preg_jit_cache_and_errors_match_php() {
    let out = compile_and_run(include_str!("../fixtures/preg_jit/cache_and_errors.php"));
    assert_eq!(out, include_str!("../fixtures/preg_jit/cache_and_errors.stdout"));
}

/// A pattern compiled before `setlocale()` is not served after it, and again after the reset.
#[test]
fn test_preg_cache_key_includes_the_ctype_locale() {
    let out = compile_and_run(include_str!("../fixtures/preg_jit/locale_key.php"));
    if out == "SKIP\n" {
        return;
    }
    assert_eq!(out, include_str!("../fixtures/preg_jit/locale_key.stdout"));
}

/// The delimiter-strip memo serves only identical patterns and never memoizes a rejected one.
#[test]
fn test_preg_strip_memo_matches_php() {
    let out = compile_and_run(include_str!("../fixtures/preg_jit/strip_memo.php"));
    assert_eq!(out, include_str!("../fixtures/preg_jit/strip_memo.stdout"));
}

/// `pcre.jit`, `pcre.backtrack_limit` and `pcre.recursion_limit` follow php's ini semantics and
/// reach the matcher: `ini_get`/`ini_set`/`ini_restore`, the backtrack-limit error, hex and
/// multiplier values, the JIT switch and `ini_get_all`.
#[test]
fn test_preg_ini_directives_match_php() {
    let out = compile_and_run(include_str!("../fixtures/preg_jit/ini.php"));
    assert_eq!(out, include_str!("../fixtures/preg_jit/ini.stdout"));
}

/// Compiled `--ini pcre.*` overrides are the startup values: `ini_get()` answers them, the
/// matcher honours them, and `ini_restore()` returns to them.
#[test]
fn test_preg_ini_startup_overrides_match_php() {
    let ini = [("pcre.backtrack_limit", "100"), ("pcre.jit", "0"), ("pcre.recursion_limit", "0x20")]
        .map(|(name, value)| (name.to_string(), value.to_string()));
    let out = compile_and_run_capture_with_ini(include_str!("../fixtures/preg_jit/ini_startup.php"), &ini).stdout;
    assert_eq!(out, include_str!("../fixtures/preg_jit/ini_startup.stdout"));
}

/// `preg_match_all()` reads only the low byte of its flags as the order mode, like php: bits
/// above it (1024, 2048) are ignored and an order byte outside 0..=2 is a ValueError.
#[test]
fn test_preg_match_all_flags_use_the_order_byte_like_php() {
    let out = compile_and_run(include_str!("../fixtures/preg_jit/match_all_flags.php"));
    assert_eq!(out, include_str!("../fixtures/preg_jit/match_all_flags.stdout"));
}

/// The preg helpers read the subject in place (no NUL-terminated copy) and the pattern by
/// length: literal, empty, binary and NUL-bearing subjects behave as in php.
#[test]
fn test_preg_helpers_read_the_subject_in_place_like_php() {
    let out = compile_and_run(include_str!("../fixtures/preg_jit/inplace_subject.php"));
    assert_eq!(out, include_str!("../fixtures/preg_jit/inplace_subject.stdout"));
}
