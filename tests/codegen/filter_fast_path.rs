//! Purpose:
//! Regression tests for the `filter_var()` fast path taken for string/int values with
//! FILTER_VALIDATE_INT/BOOL/IP/DOMAIN and a plain flag word, including the option shapes
//! Symfony's `ParameterBag::filter()` builds.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - The expected output was produced by `php -n` on the same program; the fixture mixes
//!   eligible calls (whitespace, signs, hex/octal, overflow, booleans, NULL_ON_FAILURE) with
//!   ones that must keep taking the general path (options arrays, array flags, arrays).

use crate::support::*;

/// Verifies fast-path and general-path calls agree with php for the whole fixture.
#[test]
fn filter_var_fast_path_matches_php() {
    let out = compile_and_run(
        r#"<?php
$cases = [
  ['123', FILTER_VALIDATE_INT, 0], [' 12 ', FILTER_VALIDATE_INT, 0], ['+5', FILTER_VALIDATE_INT, 0], ['-0', FILTER_VALIDATE_INT, 0],
  ['0x1A', FILTER_VALIDATE_INT, FILTER_FLAG_ALLOW_HEX], ['017', FILTER_VALIDATE_INT, FILTER_FLAG_ALLOW_OCTAL], ['017', FILTER_VALIDATE_INT, 0],
  ['9223372036854775807', FILTER_VALIDATE_INT, 0], ['9223372036854775808', FILTER_VALIDATE_INT, 0], ['abc', FILTER_VALIDATE_INT, 0],
  ['', FILTER_VALIDATE_INT, 0], ['abc', FILTER_VALIDATE_INT, FILTER_NULL_ON_FAILURE], ['1.5', FILTER_VALIDATE_INT, FILTER_NULL_ON_FAILURE],
  [42, FILTER_VALIDATE_INT, 0], [42, FILTER_VALIDATE_INT, ['flags' => FILTER_REQUIRE_SCALAR]],
  ['yes', FILTER_VALIDATE_BOOL, 0], ['off', FILTER_VALIDATE_BOOL, 0], ['', FILTER_VALIDATE_BOOL, 0], ['', FILTER_VALIDATE_BOOL, FILTER_NULL_ON_FAILURE],
  ['maybe', FILTER_VALIDATE_BOOL, 0], ['maybe', FILTER_VALIDATE_BOOL, FILTER_NULL_ON_FAILURE], ['0', FILTER_VALIDATE_BOOLEAN, FILTER_NULL_ON_FAILURE],
  ['TRUE', FILTER_VALIDATE_BOOL, ['flags' => FILTER_NULL_ON_FAILURE]], ['no', FILTER_VALIDATE_BOOL, ['flags' => FILTER_NULL_ON_FAILURE]],
  ['x', FILTER_VALIDATE_INT, ['flags' => FILTER_NULL_ON_FAILURE]], ['7', FILTER_VALIDATE_INT, ['flags' => FILTER_REQUIRE_SCALAR | FILTER_NULL_ON_FAILURE]],
  ['7', FILTER_VALIDATE_INT, ['flags' => FILTER_FORCE_ARRAY]], ['7', FILTER_VALIDATE_INT, ['flags' => FILTER_REQUIRE_ARRAY]],
  ['7', FILTER_VALIDATE_INT, ['options' => ['min_range' => 8]]], ['x', FILTER_VALIDATE_INT, ['options' => ['default' => 3]]],
  ['7', FILTER_VALIDATE_INT, ['flags' => FILTER_NULL_ON_FAILURE, 'options' => ['max_range' => 3]]], [true, FILTER_VALIDATE_INT, 0],
  [['1', 'a'], FILTER_VALIDATE_INT, 0], ['5', FILTER_VALIDATE_INT, ['flags' => FILTER_REQUIRE_SCALAR | FILTER_NULL_ON_FAILURE, 'x' => 1]],
  ['5', FILTER_VALIDATE_INT, ['flags' => FILTER_REQUIRE_SCALAR | FILTER_NULL_ON_FAILURE]], ['abc', FILTER_VALIDATE_INT, ['flags' => FILTER_REQUIRE_SCALAR | FILTER_NULL_ON_FAILURE]],
  [null, FILTER_VALIDATE_INT, ['flags' => FILTER_REQUIRE_SCALAR | FILTER_NULL_ON_FAILURE]], [null, FILTER_VALIDATE_BOOL, ['flags' => FILTER_REQUIRE_SCALAR | FILTER_NULL_ON_FAILURE]],
  [1.5, FILTER_VALIDATE_INT, ['flags' => FILTER_REQUIRE_SCALAR | FILTER_NULL_ON_FAILURE]], [3.0, FILTER_VALIDATE_INT, 0], [false, FILTER_VALIDATE_BOOL, ['flags' => FILTER_REQUIRE_SCALAR | FILTER_NULL_ON_FAILURE]],
  [true, FILTER_VALIDATE_BOOL, ['flags' => FILTER_REQUIRE_SCALAR | FILTER_NULL_ON_FAILURE]], ["1\0", FILTER_VALIDATE_INT, 0], ["1\0", FILTER_VALIDATE_BOOL, FILTER_NULL_ON_FAILURE], ["12\0x", FILTER_VALIDATE_INT, FILTER_NULL_ON_FAILURE],
  ['127.0.0.1', FILTER_VALIDATE_IP, 0], ['127.0.0.1', FILTER_VALIDATE_IP, FILTER_FLAG_IPV4 | FILTER_NULL_ON_FAILURE], ['::1', FILTER_VALIDATE_IP, FILTER_FLAG_IPV4 | FILTER_NULL_ON_FAILURE],
  ['::1', FILTER_VALIDATE_IP, FILTER_FLAG_IPV6], ['10.0.0.1', FILTER_VALIDATE_IP, FILTER_FLAG_NO_PRIV_RANGE | FILTER_NULL_ON_FAILURE], ['nope', FILTER_VALIDATE_IP, ['flags' => FILTER_NULL_ON_FAILURE]],
  ['example.com', FILTER_VALIDATE_DOMAIN, 0], ['exa mple', FILTER_VALIDATE_DOMAIN, FILTER_FLAG_HOSTNAME], ['-bad.com', FILTER_VALIDATE_DOMAIN, FILTER_FLAG_HOSTNAME | FILTER_NULL_ON_FAILURE],
  ['1.1.1.1', FILTER_VALIDATE_IP, FILTER_FORCE_ARRAY], ['1.1.1.1', FILTER_VALIDATE_IP, ['flags' => FILTER_FLAG_IPV4, 'options' => ['default' => 'd']]],
];
foreach ($cases as [$v, $f, $o]) { echo json_encode(filter_var($v, $f, $o)), "|"; var_dump(filter_var($v, $f, $o)); }
try { filter_var('5', FILTER_VALIDATE_INT, FILTER_NULL_ON_FAILURE | FILTER_THROW_ON_FAILURE); } catch (\ValueError $e) { echo $e->getMessage(), "\n"; }
try { filter_var('x', FILTER_VALIDATE_INT, FILTER_THROW_ON_FAILURE); } catch (\Throwable $e) { echo get_class($e), ':', $e->getMessage(), "\n"; }
$FV='Filter_Var'; var_dump(\FILTER_VAR('12', \FILTER_VALIDATE_INT));
"#,
    );
    assert_eq!(
        out,
        r#"123|int(123)
12|int(12)
5|int(5)
0|int(0)
26|int(26)
15|int(15)
false|bool(false)
9223372036854775807|int(9223372036854775807)
false|bool(false)
false|bool(false)
false|bool(false)
null|NULL
null|NULL
42|int(42)
42|int(42)
true|bool(true)
false|bool(false)
false|bool(false)
false|bool(false)
false|bool(false)
null|NULL
false|bool(false)
true|bool(true)
false|bool(false)
null|NULL
7|int(7)
[7]|array(1) {
  [0]=>
  int(7)
}
false|bool(false)
false|bool(false)
3|int(3)
null|NULL
1|int(1)
false|bool(false)
5|int(5)
5|int(5)
null|NULL
null|NULL
false|bool(false)
null|NULL
3|int(3)
false|bool(false)
true|bool(true)
false|bool(false)
null|NULL
null|NULL
"127.0.0.1"|string(9) "127.0.0.1"
"127.0.0.1"|string(9) "127.0.0.1"
null|NULL
"::1"|string(3) "::1"
null|NULL
null|NULL
"example.com"|string(11) "example.com"
false|bool(false)
null|NULL
["1.1.1.1"]|array(1) {
  [0]=>
  string(7) "1.1.1.1"
}
"1.1.1.1"|string(7) "1.1.1.1"
filter_var(): Argument #3 ($options) cannot use both FILTER_NULL_ON_FAILURE and FILTER_THROW_ON_FAILURE
Filter\FilterFailedException:filter validation failed: filter int not satisfied by 'x'
int(12)
"#
    );
}
