//! Purpose:
//! Regressions for checker exception states at hidden switch comparisons.
//!
//! Called from:
//! - The codegen integration harness and the CLI's check mode.
//!
//! Key details:
//! - A throwing warning joins catch bindings before subsequent typed argument checks.
//! - Label writes precede that edge; arm writes follow it.

use super::*;

const CHECKER_SWITCH_PREFIX: &str = r#"<?php
function needSwitchInt(int $value): void { var_dump($value); }
function guardedSwitchCatch(int $e, object $subject): void {
    try { switch ($subject) { case 1: break; default: break; } }
    catch (Exception $e) { echo "caught|"; }
    if ($e instanceof Exception) { echo "object|"; }
    else { needSwitchInt($e); }
}
function switchLabelWrite(?int $value, object $subject): void {
    try { switch ($subject) { case ($value ??= 7): break; default: break; } }
    catch (Exception $caught) { echo "prefix|"; }
    needSwitchInt($value);
}
function terminatingSwitchCatch(int $e, object $subject): void {
    try { switch ($subject) { case 1: break; default: break; } }
    catch (Exception $e) { echo "return|"; return; }
    needSwitchInt($e);
}
set_error_handler(function(int $level, string $message): bool { throw new Exception($message); });
guardedSwitchCatch(1, new stdClass());
switchLabelWrite(null, new stdClass());
terminatingSwitchCatch(1, new stdClass());
restore_error_handler();
"#;

/// A catch replacement and a pre-arm nullable value cannot silently reach an int parameter: the
/// hidden switch/`==` comparison warning is thrown by the error handler, the catch rebinds `$e`,
/// and php (`php -n`) raises the `TypeError` at the `int` parameter when the call runs.
#[test]
fn test_loose_comparison_batch_checker_switch_warning_joins() {
    let out = compile_and_run(r#"<?php
set_error_handler(function(int $level, string $message): bool { throw new Exception($message); });
function needComparisonInt(int $e): void {}
function checkSwitch(int $e, object $subject): void {
    try { switch ($subject) { case 1: break; default: break; } } catch (Exception $e) {}
    needComparisonInt($e);
}
function checkIf(int $e, object $subject): void {
    try { if ($subject == 1) {} } catch (Exception $e) {}
    needComparisonInt($e);
}
function beforeArms(?int $value, object $subject): void {
    try {
        switch ($subject) {
            case 1: $value ??= 1; break;
            default: $value ??= 1;
        }
    } catch (Exception $caught) {}
    needComparisonInt($value);
}
foreach ([fn() => checkSwitch(1, new stdClass()), fn() => checkIf(1, new stdClass()), fn() => beforeArms(null, new stdClass())] as $call) {
    try { $call(); echo "no error\n"; } catch (TypeError $e) { echo get_class($e), ": ", explode(', called in', $e->getMessage())[0], "\n"; }
}
"#);
    assert_eq!(
        out,
        "TypeError: needComparisonInt(): Argument #1 ($e) must be of type int, Exception given\n\
         TypeError: needComparisonInt(): Argument #1 ($e) must be of type int, Exception given\n\
         TypeError: needComparisonInt(): Argument #1 ($e) must be of type int, null given\n"
    );
}

/// Label assignments and terminating catches retain their precise continuing views and owners.
#[test]
fn test_loose_comparison_batch_checker_switch_prefix_flow() {
    let output = compile_and_run_with_heap_debug(CHECKER_SWITCH_PREFIX);
    assert!(output.success, "{}: {:.2000}", output.status, output.stderr);
    assert!(output.stdout.len() < 8192, "unexpected stdout length {}", output.stdout.len());
    assert_eq!(output.stdout, "caught|object|prefix|int(7)\nreturn|");
    assert!(output.stderr.contains("HEAP DEBUG: leak summary: clean"), "{:.2000}", output.stderr);
}
