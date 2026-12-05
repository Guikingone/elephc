//! Purpose:
//! Run tests for `unpack()` with a format the native lowering cannot decode: a format computed at
//! run time, or a literal with string, hex, float, signed or position directives.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output is what `php -n` prints for the same program (warnings are routed through an
//!   error handler so the text carries no file path).
//! - Covers every directive, `*`, repeat counts, names, `x`/`X`/`@`, the offset, the short-input
//!   warnings and the `ValueError`s.

use super::*;

/// Every `unpack()` directive over a run-time format string, quoting php's output.
#[test]
fn test_unpack_runtime_format_matches_php() {
    let out = compile_and_run(
        r####"<?php
set_error_handler(function ($no, $msg) { echo "W: ", $msg, "\n"; return true; });
function show($v) { echo json_encode($v), "\n"; }
$f = function (string $s) { return $s; };
$bin = "\x01\x02\x03\x04\x05\x06\x07\x08\xff\xfe\xfd\xfc\xfb\xfa\xf9\xf8";
show(unpack($f("a3x/A2y"), "ab\0cd "));
show(unpack($f("A*rest"), "hello  \0 \n"));
show(unpack($f("Z*s"), "abc\0def"));
show(unpack($f("Z5s"), "ab\0cdef"));
show(unpack($f("H*h"), "\xab\xcd"));
show(unpack($f("h*h"), "\xab\xcd"));
show(unpack($f("H3a"), "\xab\xcd"));
show(unpack($f("c4"), $bin));
show(unpack($f("C2a/C2b"), $bin));
show(unpack($f("s2"), $bin));
show(unpack($f("S1a/n1b/v1c"), $bin));
show(unpack($f("l/L"), $bin));
show(unpack($f("N2"), $bin));
show(unpack($f("V2"), $bin));
show(unpack($f("i/I"), $bin));
show(unpack($f("q"), $bin));
show(unpack($f("Q"), $bin));
show(unpack($f("J"), $bin));
show(unpack($f("P"), $bin));
show(unpack($f("C*"), "\x01\x02\x03"));
show(unpack($f("n*"), "\x00\x01\x00\x02\x00"));
show(unpack($f("Cfirst/x2/Clast"), "\x01\x02\x03\x04"));
show(unpack($f("C2/X1/C"), "\x01\x02\x03"));
show(unpack($f("C/@3/C"), "\x01\x02\x03\x04"));
show(unpack($f("C"), "\x07\x08", 1));
show(unpack($f("a2"), "abcdef", 3));
show(unpack($f("f"), pack("f", 1.5)));
show(unpack($f("g"), pack("g", -2.25)));
show(unpack($f("G"), pack("G", 3.5)));
show(unpack($f("d"), pack("d", 123.456)));
show(unpack($f("e"), pack("e", -0.5)));
show(unpack($f("E"), pack("E", 1e300)));
show(unpack($f("d"), pack("d", 5.0e-324)));
show(unpack($f("N"), "\x01\x02"));
show(unpack($f("a4x"), "ab"));
show(unpack($f("C3"), "\x01"));
show(unpack($f("C2n"), "\x01\x02\x03\x04"));
try { unpack($f("y"), "abc"); } catch (ValueError $e) { echo $e->getMessage(), "\n"; }
try { unpack($f("C"), "abc", 9); } catch (ValueError $e) { echo $e->getMessage(), "\n"; }
try { unpack($f("C"), "abc", -1); } catch (ValueError $e) { echo $e->getMessage(), "\n"; }
show(unpack($f("C"), ""));
show(unpack($f("a*"), ""));
show(unpack($f("Nlen/a*data"), "\x00\x00\x00\x05hello"));
show(unpack("a3x/Cy", "abc\x09"));
show(unpack("c", "\xff"));
show(unpack($f("Cx3"), "\x01\x02"));
show(unpack($f("C/x3/C"), "\x01\x02"));
show(unpack($f("C/x*/C"), "\x01\x02\x03"));
show(unpack($f("C/X3/C"), "\x01\x02"));
show(unpack($f("C/X*/C"), "\x01\x02"));
show(unpack($f("C/@9/C"), "\x01\x02"));
show(unpack($f("C/@*/C"), "\x01\x02"));
show(unpack($f("C/x0/C"), "\x01\x02"));
show(unpack($f("C/@0/C"), "\x01\x02"));
"####,
    );
    assert_eq!(
        out,
        r####"{"x":"ab\u0000","y":"cd"}
{"rest":"hello"}
{"s":"abc"}
{"s":"ab"}
{"h":"abcd"}
{"h":"badc"}
{"a":"abc"}
{"1":1,"2":2,"3":3,"4":4}
{"a1":1,"a2":2,"b1":3,"b2":4}
{"1":513,"2":1027}
{"a":513,"b":772,"c":1541}
{"1":134678021}
{"1":16909060,"2":84281096}
{"1":67305985,"2":134678021}
{"1":134678021}
{"1":578437695752307201}
{"1":578437695752307201}
{"1":72623859790382856}
{"1":578437695752307201}
{"1":1,"2":2,"3":3}
{"1":1,"2":2}
{"first":1,"last":4}
{"1":2,"2":2}
{"1":4}
{"1":8}
{"1":"de"}
{"1":1.5}
{"1":-2.25}
{"1":3.5}
{"1":123.456}
{"1":-0.5}
{"1":1.0e+300}
{"1":5.0e-324}
W: unpack(): Type N: not enough input values, need 4 values but only 2 were provided
false
W: unpack(): Type a: not enough input values, need 4 values but only 2 were provided
false
W: unpack(): Type C: not enough input values, need 1 values but only 0 were provided
false
{"n1":1,"n2":2}
Invalid format type y
unpack(): Argument #3 ($offset) must be contained in argument #2 ($data)
unpack(): Argument #3 ($offset) must be contained in argument #2 ($data)
W: unpack(): Type C: not enough input values, need 1 values but only 0 were provided
false
{"1":""}
{"len":5,"data":"hello"}
{"x":"abc","y":9}
{"1":-1}
{"x3":1}
W: unpack(): Type x: not enough input values, need 1 values but only 0 were provided
false
W: unpack(): Type C: not enough input values, need 1 values but only 0 were provided
false
{"1":1}
W: unpack(): Type X: '*' ignored
{"1":1}
W: unpack(): Type @: outside of string
{"1":2}
W: unpack(): Type @: outside of string
{"1":1}
{"1":2}
{"1":2}
"####
    );
}

/// `unpack` named by a string reaches the same decoder with the run-time format its wrapper
/// receives, as php's `$f = 'unpack'; $f(...)` does.
#[test]
fn test_unpack_named_by_a_string_matches_php() {
    let out = compile_and_run(
        r####"<?php
$f = 'unpack';
echo json_encode($f("n2/Cc", "\x00\x01\x00\x02\x07")), "\n";
echo json_encode(array_map('unpack', ["Na"], ["\x00\x00\x00\x05"])), "\n";
"####,
    );
    assert_eq!(out, "{\"1\":1,\"2\":2,\"c\":7}\n[{\"a\":5}]\n");
}
