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

/// Any store whose type is not the declared plain scalar's has to widen the parameter, not only
/// the ones that merge to a union: `$x = null` into `int &$x` printed `int(9223372036854775806)`
/// and the same store through an alias exited 139.
#[test]
fn test_ref_param_store_outside_declared_scalar() {
    let out = compile_and_run(
        r#"<?php
function t_nil(int &$x) { $x = null; var_dump($x); }
function t_nil_alias(int &$x) { $a =& $x; $a = null; var_dump($x); }
function t_str(int &$x) { $x = "s"; var_dump($x); }
function t_float(int &$x) { $x = 1.5; var_dump($x); }
function t_int_in_float(float &$x) { $x = 2; var_dump($x); }
function t_nil_str(string &$x) { $x = null; var_dump($x); }
function t_keep(int &$x) { $x = $x + 1; var_dump($x); }
$a = 1; t_nil($a); var_dump($a);
$b = 1; t_nil_alias($b); var_dump($b);
$c = 1; t_str($c); var_dump($c);
$d = 1; t_float($d); var_dump($d);
$e = 1.5; t_int_in_float($e); var_dump($e);
$f = "x"; t_nil_str($f); var_dump($f);
$g = 1; t_keep($g); var_dump($g);
"#,
    );
    assert_eq!(
        out,
        "NULL\nNULL\nNULL\nNULL\nstring(1) \"s\"\nstring(1) \"s\"\nfloat(1.5)\nfloat(1.5)\n\
int(2)\nint(2)\nNULL\nNULL\nint(2)\nint(2)\n"
    );
}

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
