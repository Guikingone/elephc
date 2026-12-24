//! Purpose:
//! Regression table for the rounding of `number_format()`.
//!
//! Called from:
//! - `cargo test --test codegen_tests_data` through Rust's test harness.
//!
//! Key details:
//! - php rounds half away from zero before formatting (`number_format(1234.5)` is `1,235`),
//!   where `printf` alone rounds an exact half to even. The table puts `round()` beside it over
//!   negative decimals, binary near-halves, zeros, large and non-finite values. Expected output
//!   is `php -n`'s.

use crate::support::*;

/// `number_format()` and `round()` print php's digits for every value and precision.
#[test]
fn test_number_format_rounds_half_away_from_zero() {
    let out = compile_and_run(include_str!("fixtures/number_format_rounding.php"));
    assert_eq!(out, include_str!("fixtures/number_format_rounding.out"));
}

/// Separators of any length, empty ones included, are written whole, and nothing else is.
#[test]
fn test_number_format_separators_of_any_length() {
    let out = compile_and_run(include_str!("fixtures/number_format_separators.php"));
    assert_eq!(out, include_str!("fixtures/number_format_separators.out"));
}
