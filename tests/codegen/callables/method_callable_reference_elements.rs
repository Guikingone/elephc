//! Purpose:
//! Regression tests for `call_user_func_array()` with `[&$v]` on a method callable: the element
//! binds the caller's variable for a by-reference parameter and passes its value otherwise.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output was produced by php 8.5 on the same source.

use crate::support::*;

/// A callable array or `"Class::method"` string keeps `&$v` elements, so the method writes the
/// caller's variable without a by-value warning.
#[test]
fn test_call_user_func_array_method_callables_bind_reference_elements() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
class O { public function m(&$x) { $x = $x + 1; } public static function s(&$x) { $x = $x + 10; }
    public function val($x) { echo "val $x\n"; } public static function sval($x) { echo "sval $x\n"; } }
$o = new O; $v = 65;
call_user_func_array([$o, 'm'], [&$v]); echo $v, "\n";
call_user_func_array(['O', 's'], [&$v]); echo $v, "\n";
call_user_func_array([O::class, 's'], [&$v]); echo $v, "\n";
call_user_func_array('O::s', [&$v]); echo $v, "\n";
call_user_func_array([$argc > 0 ? $o : null, 'm'], [&$v]); echo $v, "\n";
call_user_func_array([$o, 'val'], [&$v]);
call_user_func_array('O::sval', [&$v]);
call_user_func_array([$o, 'val'], ['x' => &$v]);
call_user_func_array('strrev', [&$v]); echo strrev((string) $v), "\n";
$method = $argc > 0 ? 'm' : 'val';
call_user_func_array([$o, $method], [&$v]); echo $v, "\n";
"#,
    );
    assert!(out.success, "stdout={:?}\nstderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "66\n76\n86\n96\n97\nval 97\nsval 97\nval 97\n79\n98\n", "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
