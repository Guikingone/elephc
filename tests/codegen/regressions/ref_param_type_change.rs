//! Purpose:
//! A write through a by-reference parameter, or through a local bound to it with `$a =& $p`,
//! that changes the value's type must reach the caller like php's does.
//!
//! Called from:
//! - `cargo test --test codegen_tests` through Rust's test harness.
//!
//! Key details:
//! - Every expected string is `php -n` 8.5's output on the same program.
//! - php checks a by-reference parameter's declared type on entry only; a later write may store
//!   any type, so the cell has to be boxed for a callee and its callers to agree.

use crate::support::*;

/// `function t(int &$x) { $a =& $x; $a = "s"; }` exited 139 and `array &$x` was refused with
/// "cannot reassign $a from array to string".
#[test]
fn test_ref_param_alias_write_changes_type() {
    let out = compile_and_run(
        r#"<?php
function t_int(int &$x) { $a =& $x; $a = "s"; var_dump($x); }
function t_arr(array &$x) { $a =& $x; $a = "s"; var_dump($x); }
function t_any(&$x) { $a =& $x; $a = "s"; var_dump($x); }
function t_null(?int &$x) { $a =& $x; $a = [1]; var_dump($x); }
$v = 1; t_int($v); var_dump($v);
$w = [1]; t_arr($w); var_dump($w);
$u = 1.5; t_any($u); var_dump($u);
$n = 4; t_null($n); var_dump($n);
"#,
    );
    assert_eq!(
        out,
        "string(1) \"s\"\nstring(1) \"s\"\nstring(1) \"s\"\nstring(1) \"s\"\nstring(1) \"s\"\nstring(1) \"s\"\n\
array(1) {\n  [0]=>\n  int(1)\n}\narray(1) {\n  [0]=>\n  int(1)\n}\n"
    );
}
