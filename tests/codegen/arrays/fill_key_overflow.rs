//! Purpose:
//! Regression tests for `array_fill()` start indexes whose run of keys would pass `PHP_INT_MAX`.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - php 8.5 throws `Error: Cannot add element to the array as the next element is already
//!   occupied` once the last key would exceed `PHP_INT_MAX`; the compiled call wrapped the key
//!   instead. Expected output comes from `php -n`.

use crate::support::*;

/// `array_fill()` throws when `start + count - 1` passes `PHP_INT_MAX`, and fills exactly up to it.
#[test]
fn test_array_fill_throws_when_the_last_key_would_overflow() {
    let out = compile_and_run(r#"<?php
$big = $argc > 0 ? PHP_INT_MAX : 1;
foreach ([[$big - 1, 3], [$big, 2], [$big - 2, 3], [$big, 1], [-5, 3], [$big, 0]] as [$s, $n]) {
  try { $a = array_fill($s, $n, 1); echo count($a), ":", implode(",", array_keys($a)) === "" ? "" : "k", "\n"; } catch (\Throwable $e) { echo get_class($e), ":", $e->getMessage(), "\n"; }
}
"#);
    let overflow = "Error:Cannot add element to the array as the next element is already occupied\n";
    assert_eq!(out, format!("{overflow}{overflow}3:k\n1:k\n3:k\n0:\n"));
}
