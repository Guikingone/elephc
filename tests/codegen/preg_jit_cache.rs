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
