//! Purpose:
//! Verifies php's `date.timezone` directive: `ini_set`, `ini_restore` and `--ini` choose the
//! default zone of the date functions, DateTime and `strtotime()`.
//!
//! Called from:
//! - The string codegen test module through the real compiler CLI.
//!
//! Key details:
//! - Expected texts come from `php -n` running the same scripts.
//! - Every zone used is away from UTC, so an ignored directive changes the output.

use crate::support::*;

/// The directive drives every date surface, also after a DateTime computation switched zones
/// internally, and `ini_restore()` returns to UTC.
#[test]
fn test_date_timezone_ini_set_reaches_date_functions() {
    let out = compile_and_run(
        r#"<?php
echo (new DateTime('2024-07-01 12:00'))->format('P'), "\n";
var_dump(ini_set('date.timezone', 'Europe/Paris'));
echo strtotime('now', 1729989000), ' ', strtotime('2024-07-01 12:00'), ' ', date_default_timezone_get(), ' ', date('H:i P', 0), ' ', (new DateTime('2024-07-01 12:00'))->format('c'), ' ', mktime(12, 0, 0, 7, 1, 2024), "\n";
ini_restore('date.timezone');
echo date_default_timezone_get(), ' ', date('H:i', 0), "\n";
$name = 'date.' . ($argc > 9 ? 'x' : 'timezone');
ini_set($name, 'Asia/Tokyo');
echo ini_get($name), ' ', date_default_timezone_get(), ' ', date('H:i', 0), "\n";
"#,
    );
    assert_eq!(out, "+00:00\nstring(3) \"UTC\"\n1729992600 1719828000 Europe/Paris 01:00 +01:00 2024-07-01T12:00:00+02:00 1719828000\nUTC 00:00\nAsia/Tokyo Asia/Tokyo 09:00\n");
}

/// An unknown name, an offset and the empty string are refused with php's warning, and a zone
/// chosen by `date_default_timezone_set()` outranks the directive.
#[test]
fn test_date_timezone_ini_refusals_and_explicit_zone() {
    let out = compile_and_run_capture(
        r#"<?php
ini_set('date.timezone', 'Europe/Paris');
foreach (['Nope/Zone', '', '+02:00', 'a|b'] as $name) {
    var_dump(ini_set('date.timezone', $name));
}
echo ini_get('date.timezone'), ' ', date_default_timezone_get(), "\n";
date_default_timezone_set('Asia/Tokyo');
ini_set('date.timezone', 'America/New_York');
echo ini_get('date.timezone'), ' ', date_default_timezone_get(), ' ', date('H:i', 0), "\n";
ini_restore('date.timezone');
echo ini_get('date.timezone'), ' ', date_default_timezone_get(), "\n";
"#,
    );
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "bool(false)\nbool(false)\nbool(false)\nbool(false)\nEurope/Paris Europe/Paris\nAmerica/New_York Asia/Tokyo 09:00\nUTC Asia/Tokyo\n");
    for name in ["Nope/Zone", "", "+02:00", "a|b"] {
        let warning = format!("Warning: ini_set(): Invalid date.timezone value '{name}', using 'Europe/Paris' instead");
        assert!(out.stderr.contains(&warning), "{}", out.stderr);
    }
}

/// `--ini date.timezone` is the startup zone, and `ini_restore()` returns to it.
#[test]
fn test_date_timezone_startup_ini_value() {
    let out = compile_cli_file_and_run_with_flags(
        r#"<?php
echo date_default_timezone_get(), ' ', date('H:i', 0), ' ', ini_get('date.timezone'), "\n";
ini_set('date.timezone', 'Asia/Tokyo');
echo date('H:i', 0), "\n";
ini_restore('date.timezone');
echo date('H:i', 0), ' ', strtotime('2024-07-01 12:00'), "\n";
"#,
        &["--ini", "date.timezone=Europe/Paris"],
    );
    assert_eq!(out, "Europe/Paris 01:00 Europe/Paris\n09:00\n01:00 1719828000\n");
}
