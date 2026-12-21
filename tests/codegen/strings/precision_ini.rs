//! Purpose:
//! Verifies php's `precision` directive: `ini_set`, `ini_get`, `ini_restore` and the `--ini`
//! startup value change how every float is converted to a string.
//!
//! Called from:
//! - The string codegen test module through the real compiler CLI.
//!
//! Key details:
//! - Expected texts come from `php -n` running the same scripts.

use crate::support::*;

/// One script covering set, refused values, `-1`, restore and `var_dump`/`json_encode` (unaffected).
const SCRIPT: &str = r#"<?php
echo ini_get('precision'), "|", var_export(ini_set('precision', '5'), true), "|", ini_get('precision'), "\n";
echo 1/3, " ", 123456789.123, " ", 1e20, " ", 0.1+0.2, " ", -2/3, "\n";
$f = 2/3; echo "interp: $f ", strval($f), " ", print_r($f, true), " ", implode(",", [$f, 1.5]), "\n";
var_dump(ini_set('precision', '12')); echo 1/3, "\n";
var_dump(ini_set('precision', '0')); echo 1/3, " ", 2.5, "\n";
var_dump(ini_set('precision', '-1')); echo 1/3, " ", 0.1+0.2, " ", 1e100, "\n";
var_dump(ini_set('precision', '-2')); echo ini_get('precision'), "\n";
var_dump(ini_set('precision', '17')); echo 0.1, " ", 1/3, "\n";
var_dump(ini_set('precision', 'abc')); echo ini_get('precision'), " ", 1/3, "\n";
ini_restore('precision'); echo ini_get('precision'), " ", 1/3, "\n";
ini_set('precision', '30'); echo 1/3, "\n"; var_dump(1/3); echo json_encode(1/3), "\n";
"#;

/// `precision` follows php through `ini_set()` and `ini_restore()`.
#[test]
fn test_precision_ini_set_and_restore_follow_php() {
    let out = compile_and_run(SCRIPT);
    let expected = "14|'14'|5\n0.33333 1.2346E+8 1.0E+20 0.3 -0.66667\ninterp: 0.66667 0.66667 0.66667 0.66667,1.5\nstring(1) \"5\"\n0.333333333333\nstring(2) \"12\"\n0.3 2\nstring(1) \"0\"\n0.3333333333333333 0.30000000000000004 1.0E+100\nbool(false)\n-1\nstring(2) \"-1\"\n0.10000000000000001 0.33333333333333331\nstring(2) \"17\"\nabc 0.3\n14 0.33333333333333\n0.333333333333333314829616256247\nfloat(0.3333333333333333)\n0.3333333333333333\n";
    assert_eq!(out, expected);
}

/// `--ini precision=4` is the startup value, and `ini_restore()` returns to it.
#[test]
fn test_precision_startup_ini_value() {
    let out = compile_cli_file_and_run_with_flags(
        r#"<?php
echo ini_get("precision"), " ", 1/3, "\n";
ini_set("precision", "8");
echo 1/3, "\n";
ini_restore("precision");
echo ini_get("precision"), " ", 1/3, "\n";
"#,
        &["--ini", "precision=4"],
    );
    assert_eq!(out, "4 0.3333\n0.33333333\n4 0.3333\n");
}
