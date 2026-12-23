//! Purpose:
//! Regression tests for the file an engine error names when the statement that raised it is in an
//! included file: the shared throw helpers and throw tails must stamp the caller's file, not the
//! entry script's.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Both fixtures go through the CLI, which is what attributes each declaration to its file.
//! - The expected lines are what `php -n` prints for the same project.

use crate::support::*;
use std::fs;

/// Failing statements of an included file that raise through the shared throw helpers: member
/// calls on a non-object, an undefined method, a short argument list, TypeError, ValueError, a
/// missing class and modulo by zero. Each caught error names that file and, where the line is
/// already php's, that line. The short argument list asserts the file only: php names the callee's
/// line, elephc still names the calling one.
#[test]
fn test_caught_errors_raised_in_an_included_file_name_that_file() {
    let out = compile_cli_files_and_run(
        &[
            (
                "lib/raise.php",
                r#"<?php
function raise(string $kind, mixed $o, array $a): mixed {
    switch ($kind) {
        case 'nonobject': return $o->missing();
        case 'undefined': return $o->nope(1);
        case 'arity': return $o->one();
        case 'type': return array_push($o, 1);
        case 'value': return str_repeat('x', -count($a));
        case 'class': return new ('Nope' . count($a))();
        case 'mod': return 1 % count([]);
    }
    return null;
}
class Target { public function one(int $a) { return $a; } }
"#,
            ),
            (
                "main.php",
                r#"<?php
require __DIR__ . '/lib/raise.php';
$t = new Target;
foreach (['nonobject' => 5, 'undefined' => $t, 'arity' => $t, 'type' => 5, 'value' => null, 'class' => null, 'mod' => null] as $kind => $o) {
    try { raise($kind, $o, [1]); echo "$kind: none\n"; }
    catch (\Throwable $e) { echo $kind, ': ', get_class($e), '|', basename($e->getFile()), $kind === 'arity' ? '' : ':' . $e->getLine(), "\n"; }
}
"#,
            ),
        ],
        "main.php",
    );
    assert_eq!(
        out,
        "nonobject: Error|raise.php:4\nundefined: Error|raise.php:5\narity: ArgumentCountError|raise.php\n\
         type: TypeError|raise.php:7\nvalue: ValueError|raise.php:8\nclass: Error|raise.php:9\n\
         mod: DivisionByZeroError|raise.php:10\n"
    );
}

/// The same errors left uncaught: php's fatal report names the included file and line, for `Error`,
/// `ArgumentCountError`, `TypeError` and `ValueError`.
#[test]
fn test_uncaught_errors_raised_in_an_included_file_name_that_file() {
    let dir = make_cli_test_dir("elephc_uncaught_included");
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(
        dir.join("lib/boom.php"),
        r#"<?php
function boom(string $kind, mixed $o): mixed {
    if ($kind === 'error') { return $o->missing(); }
    if ($kind === 'count') { return $o->one(); }
    if ($kind === 'type') { return array_push($o, 1); }
    return str_repeat('x', -strlen($kind));
}
class Target { public function one(int $a) { return $a; } }
"#,
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
require __DIR__ . '/lib/boom.php';
boom($argv[1], $argv[1] === 'count' ? new Target : 5);
"#,
    )
    .unwrap();
    let compiled = elephc_cli_command(&dir)
        .arg(dir.join("main.php"))
        .output()
        .expect("failed to run elephc CLI");
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    for (kind, class, line) in [
        ("error", "Error", 3),
        ("count", "ArgumentCountError", 0),
        ("type", "TypeError", 5),
        ("value", "ValueError", 6),
    ] {
        let run = run_binary_with_args(&dir.join("main"), &dir, &[kind]);
        let report = format!(
            "{}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert!(!run.status.success(), "{kind} must end the program: {report}");
        assert!(report.contains(&format!("Uncaught {class}: ")), "{kind}: {report}");
        // Line 0: the file only. php names the callee's line for a short argument list, elephc
        // still names the calling one.
        let place = if line == 0 { String::new() } else { line.to_string() };
        assert!(report.contains(&format!("lib/boom.php:{place}")), "{kind}: {report}");
        assert!(
            report.contains(&format!("lib/boom.php on line {place}")),
            "{kind}: {report}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

/// Errors raised by code that has no file of its own (a prelude class body, a runtime helper)
/// name the included file and line of the statement that reached it: a `DateTimeZone` and a
/// `DateTime` constructor, `mb_strlen()`, `json_decode()` with `JSON_THROW_ON_ERROR` and
/// `random_int()`. A raise in the entry file afterwards names the entry file again.
#[test]
fn test_errors_raised_by_library_code_name_the_calling_included_file() {
    let out = compile_cli_files_and_run(
        &[
            (
                "lib/raise.php",
                r#"<?php
function raise(string $kind, string $arg): void {
    switch ($kind) {
        case 'zone': new DateTimeZone($arg); break;
        case 'date': new DateTime($arg); break;
        case 'mb': mb_strlen("a", $arg); break;
        case 'json': json_decode($arg, false, 512, JSON_THROW_ON_ERROR); break;
        case 'random': random_int(5, strlen($arg)); break;
    }
}
"#,
            ),
            (
                "main.php",
                r#"<?php
require __DIR__ . '/lib/raise.php';
function show(string $kind, Throwable $e): void {
    echo $kind, ': ', get_class($e), '|', basename($e->getFile()), ':', $e->getLine(), "\n";
}
foreach (['zone' => 'no/zone', 'date' => 'nonsense here', 'mb' => 'bogus', 'json' => '{', 'random' => 'x'] as $kind => $arg) {
    try { raise($kind, $arg); echo "$kind: none\n"; }
    catch (Throwable $e) { show($kind, $e); }
}
try { new DateTimeZone('no/zone'); }
catch (Throwable $e) { show('entry', $e); }
"#,
            ),
        ],
        "main.php",
    );
    assert_eq!(
        out,
        "zone: DateInvalidTimeZoneException|raise.php:4\ndate: DateMalformedStringException|raise.php:5\n\
         mb: ValueError|raise.php:6\njson: JsonException|raise.php:7\nrandom: ValueError|raise.php:8\n\
         entry: DateInvalidTimeZoneException|main.php:10\n"
    );
}
