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

/// Floats serialized under each `serialize_precision`: `var_dump`, `var_export`, `json_encode`
/// and `serialize`, with `echo` following `precision` alone.
const SERIALIZE_SCRIPT: &str = r#"<?php
$values = [0.0, -0.0, 0.1, 1/3, -2/3, 2.5, 5.0, 25.0, 100.0, 100000.0, 123456.7, 1.0E+20, 0.00001234, 1.5E-7];
foreach (['-1', '0', '1', '3', '5', '14', '17', '20'] as $precision) {
    ini_set('serialize_precision', $precision);
    echo "== ", ini_get('serialize_precision'), "\n";
    foreach ($values as $value) {
        $v = $argc > 0 ? $value : 0.0;
        echo json_encode($v), " ", serialize($v), " ", var_export($v, true), " ", $v, " ";
        var_dump($v);
    }
    echo json_encode([INF === 1.0, 1.0E+25]), " ";
    var_export([1.0, 0.1]);
    echo "\n";
}
var_dump(ini_set('serialize_precision', '-2'), ini_get('serialize_precision'));
ini_set('serialize_precision', '3');
ini_set('precision', '-1');
echo 1/3, " ", strval(2/3), "\n";
ini_restore('serialize_precision');
ini_restore('precision');
echo ini_get('serialize_precision'), " ", json_encode(1/3), " ", 1/3, "\n";
"#;

/// `serialize_precision` follows php for every serializer, and `ini_restore()` returns to -1.
#[test]
fn test_serialize_precision_follows_php() {
    let out = compile_and_run(SERIALIZE_SCRIPT);
    assert_eq!(out, include_str!("serialize_precision.out"));
}

/// `--ini serialize_precision=4` is the startup value.
#[test]
fn test_serialize_precision_startup_ini_value() {
    let out = compile_cli_file_and_run_with_flags(
        r#"<?php
echo ini_get("serialize_precision"), " ", json_encode(1/3), " ";
var_export(2/3);
"#,
        &["--ini", "serialize_precision=4"],
    );
    assert_eq!(out, "4 0.3333 0.6667");
}

/// `ini_set()` reads either precision directive with C's `atoi`, so `1e3` is 1 and `0x10` is 0.
#[test]
fn test_precision_directives_are_read_with_atoi() {
    let out = compile_and_run(
        r#"<?php
$third = $argc > 0 ? 1/3 : 0.0;
foreach (['1e3', '0x10', ' 7', '+3', '-1', '3.9', 'abc', '', '1e1', '   -1x', '4294967299'] as $text) {
    foreach (['precision', 'serialize_precision'] as $name) {
        $set = ini_set($name, $text) !== false;
        echo $name, " '", $text, "' ", $set ? "set" : "refused", " '", ini_get($name), "' ", $third, " ", json_encode($third), "\n";
        ini_restore($name);
    }
}
"#,
    );
    assert_eq!(out, include_str!("precision_atoi.out"));
}

/// `var_export()` and `serialize()` cut `INF`, `-INF` and `NAN` to `serialize_precision`
/// characters as php does, while `var_dump()` prints them whole.
#[test]
fn test_non_finite_floats_follow_serialize_precision() {
    let out = compile_and_run(
        r#"<?php
$inf = $argc > 0 ? INF : 0.0;
foreach (['-1', '0', '1', '2', '3', '4', '17'] as $precision) {
    ini_set('serialize_precision', $precision);
    echo $precision, ": ", var_export($inf, true), " ", var_export(-$inf, true), " ", var_export(NAN, true), " ", serialize([$inf, -$inf, NAN]), " ";
    var_export([NAN, -$inf]);
    echo "\n";
    var_dump($inf, -$inf, NAN);
}
"#,
    );
    assert_eq!(out, include_str!("nonfinite_precision.out"));
}

/// Interpreted code renders floats at `serialize_precision` like compiled code and php.
#[test]
fn test_eval_serializers_follow_serialize_precision() {
    let out = compile_cli_file_and_run_with_flags(
        r#"<?php
ini_set('serialize_precision', '17'); // makes ini_set() available to the fragment
ini_restore('serialize_precision');
$code = <<<'PHP'
foreach (['-1', '0', '3', '17'] as $precision) {
    ini_set('serialize_precision', $precision);
    foreach ([1/3, -0.0, 5.0, 1.0E+25, 1.5E-7] as $v) {
        echo json_encode($v), " ", serialize($v), " ", var_export($v, true), " ";
        var_dump($v);
    }
    echo serialize([INF, NAN]), " ", var_export(-INF, true), " ", var_export(NAN, true), " ";
    var_dump(INF);
}
ini_restore('serialize_precision');
echo json_encode(1/3), "\n";
PHP;
eval($argc > 0 ? $code : '');
"#,
        &["--with-eval"],
    );
    assert_eq!(out, include_str!("eval_serialize_precision.out"));
}

/// `ini_set('html_errors')` switches `trigger_error()` between php's two layouts at run time.
#[test]
fn test_html_errors_ini_set_switches_the_warning_layout() {
    let out = compile_and_run_capture_raw(
        r#"<?php
function warn() { trigger_error('w<b>', E_USER_WARNING); }
echo var_export(ini_get('html_errors'), true), "\n"; warn();
foreach (['1', 'On', 'off', 'yes', '0', '2x', 'abc'] as $value) {
    $old = ini_set('html_errors', $value);
    echo $value, " was ", $old, " now ", ini_get('html_errors'), "\n"; warn();
}
ini_set('html_errors', '1'); ini_restore('html_errors'); echo ini_get('html_errors'), "\n"; warn();
"#,
    );
    assert!(out.success, "{}", out.stderr);
    let mut expected = String::from("'0'\n");
    let plain = "\nWarning: w<b> in FILE on line 2\n";
    let html = "<br />\n<b>Warning</b>:  w<b> in <b>FILE</b> on line <b>2</b><br />\n";
    expected.push_str(plain);
    for (value, old, on) in [
        ("1", "0", true), ("On", "1", true), ("off", "On", false), ("yes", "off", true),
        ("0", "yes", false), ("2x", "0", true), ("abc", "2x", false),
    ] {
        expected.push_str(&format!("{value} was {old} now {value}\n"));
        expected.push_str(if on { html } else { plain });
    }
    expected.push_str("0\n");
    expected.push_str(plain);
    assert_eq!(blank_diagnostic_paths(&out.stdout), expected);
}

/// Engine warnings, `trigger_error()` notices and deprecations follow the live `html_errors`, with
/// and without an error handler declining them. The fixture's output is `php -n` 8.5.10's.
#[test]
fn test_html_errors_formats_engine_warnings() {
    let out = compile_and_run_capture_raw(
        r#"<?php
function run(int $n) {
    $a = [1];
    echo $a[5 + $n];
    $x = [1, $n];
    echo "v" . $x, "\n";
    var_dump(unserialize("x:bad" . $n));
    trigger_error("n<o>", E_USER_NOTICE);
    trigger_error("d", E_USER_DEPRECATED);
    echo @$a[9 + $n];
}
run($argc - 1);
ini_set('html_errors', '1');
run($argc - 1);
set_error_handler(function (int $no, string $m) { echo "H$no $m\n"; return false; });
run($argc - 1);
ini_set('html_errors', '0');
run($argc - 1);
"#,
    );
    assert!(out.success, "{}", out.stderr);
    assert_eq!(blank_diagnostic_paths(&out.stdout), include_str!("html_errors_engine.out"));
}

/// Replaces the per-run script path of every located diagnostic, in either layout, with `FILE`.
fn blank_diagnostic_paths(stdout: &str) -> String {
    let mut normalized = String::new();
    for line in stdout.split_inclusive('\n') {
        match (line.find(" in "), line.find(" on line ")) {
            (Some(start), Some(end)) => {
                let open = if line[start + 4..].starts_with("<b>") { "<b>FILE</b>" } else { "FILE" };
                normalized.push_str(&format!("{}{open}{}", &line[..start + 4], &line[end..]));
            }
            _ => normalized.push_str(line),
        }
    }
    normalized
}
