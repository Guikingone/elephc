//! Purpose:
//! Regression tests for builtins whose flag or selector argument is known only at run time:
//! direct, by name, first-class and through `array_map`.
//!
//! Called from:
//! - `cargo test --test codegen_tests_data` through Rust's test harness.
//!
//! Key details:
//! - The expected output was produced by `php -n` on the same source.

use crate::support::*;

/// Every value-dependent builtin takes its flag or selector at run time and answers as php does.
#[test]
fn test_value_dependent_builtins_take_run_time_arguments() {
    let out = compile_and_run_capture(
        r##"<?php
function mx(mixed $v): mixed { return $v; }
function show(mixed $v): void { echo json_encode($v), "\n"; }
$s = "the cat sat on the mat";
foreach ([0, 1, 2] as $f) {
    show(str_word_count($s, mx($f)));
    $n = 'str_word_count'; show($n($s, mx($f)));
    $c = str_word_count(...); show($c($s, $f));
    show(array_map('str_word_count', [$s], [mx($f)]));
}
show(str_word_count($s, format: mx(1)));
show(str_word_count(...mx([$s, 2])));
try { str_word_count($s, mx(7)); } catch (ValueError $e) { echo $e->getMessage(), "\n"; }
try { str_word_count($s, mx([])); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
foreach ([0, 1, 2, 3, 4] as $m) {
    $r = count_chars("abba", mx($m)); show($m < 3 ? array_filter($r) : strlen($r));
    $n = 'count_chars'; $r = call_user_func_array($n, ["abba", $m]); show($m < 3 ? array_filter($r) : strlen($r));
}
try { count_chars("a", mx(9)); } catch (ValueError $e) { echo $e->getMessage(), "\n"; }
$h = ['a' => 1, 'b' => 2, 'c' => 3];
foreach ([true, false] as $p) {
    show(array_chunk($h, 2, mx($p)));
    show(array_slice($h, 1, 2, mx($p)));
    show(array_slice([5, 6, 7], 1, 2, mx($p)));
    show(array_chunk([5, 6, 7], 2, mx($p)));
    $n = 'array_slice'; show($n($h, 1, null, $p));
    $n = 'array_chunk'; show($n($h, 2, $p));
}
interface I {} trait T {} class P {} class B extends P implements I { use T; }
foreach (["1", true, 0] as $a) {
    var_dump((bool) class_implements(new B, mx($a)));
    show(class_implements(new B, mx($a)));
    show(class_parents(new B, mx($a)));
    show(class_uses(new B, mx($a)));
    $n = 'class_implements'; show($n(new B, $a));
}
show(extension_loaded(mx("standard")));
show(extension_loaded(mx("nope")));
$n = $argc > 5 ? 'strlen' : 'extension_loaded'; show($n("json"));
show(phpversion(mx("nope")));
show(phpversion(mx(null)) === PHP_VERSION);
$n = 'phpversion'; show($n("nope"));
show(function_exists(mx("strlen")));
show(function_exists(mx("nope_fn")));
show(count(get_loaded_extensions(mx(0))) > 3);
show(spl_autoload_extensions(mx(null)));
show(spl_autoload_extensions(mx(".php")));
$old = spl_autoload_extensions();
show(spl_autoload_extensions(mx(str_repeat(".x", 3))));
show([$old, spl_autoload_extensions()]);
set_error_handler(function ($n, $m) { echo "[$n $m]\n"; return true; });
show(html_entity_decode("&eacute;&amp;", ENT_QUOTES, mx("UTF-8")));
show(html_entity_decode("&amp;", ENT_QUOTES, mx("nope")));
$n = 'html_entity_decode'; show($n("&lt;x&gt;"));
show(str_word_count($s, mx(null)));
show(extension_loaded(mx(5)));
"##,
    );
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, r##"6
6
6
[6]
["the","cat","sat","on","the","mat"]
["the","cat","sat","on","the","mat"]
["the","cat","sat","on","the","mat"]
[["the","cat","sat","on","the","mat"]]
{"0":"the","4":"cat","8":"sat","12":"on","15":"the","19":"mat"}
{"0":"the","4":"cat","8":"sat","12":"on","15":"the","19":"mat"}
{"0":"the","4":"cat","8":"sat","12":"on","15":"the","19":"mat"}
[{"0":"the","4":"cat","8":"sat","12":"on","15":"the","19":"mat"}]
["the","cat","sat","on","the","mat"]
{"0":"the","4":"cat","8":"sat","12":"on","15":"the","19":"mat"}
str_word_count(): Argument #2 ($format) must be a valid format value
str_word_count(): Argument #2 ($format) must be of type int, array given
{"97":2,"98":2}
{"97":2,"98":2}
{"97":2,"98":2}
{"97":2,"98":2}
[]
[]
2
2
254
254
count_chars(): Argument #2 ($mode) must be between 0 and 4 (inclusive)
[{"a":1,"b":2},{"c":3}]
{"b":2,"c":3}
{"1":6,"2":7}
[[5,6],{"2":7}]
{"b":2,"c":3}
[{"a":1,"b":2},{"c":3}]
[[1,2],[3]]
{"b":2,"c":3}
[6,7]
[[5,6],[7]]
{"b":2,"c":3}
[[1,2],[3]]
bool(true)
{"I":"I"}
{"P":"P"}
{"T":"T"}
{"I":"I"}
bool(true)
{"I":"I"}
{"P":"P"}
{"T":"T"}
{"I":"I"}
bool(true)
{"I":"I"}
{"P":"P"}
{"T":"T"}
{"I":"I"}
true
false
true
false
true
false
true
false
true
".inc,.php"
".php"
".x.x.x"
[".php",".x.x.x"]
"\u00e9&"
[2 html_entity_decode(): Charset "nope" is not supported, assuming UTF-8]
"&"
"<x>"
[8192 str_word_count(): Passing null to parameter #2 ($format) of type int is deprecated]
6
false
"##, "{}", out.stderr);
}

/// A builtin named by a callable chosen at run time compiles, although only `strlen` runs.
#[test]
fn test_a_dynamic_callable_may_name_a_value_dependent_builtin() {
    for name in [
        "str_word_count",
        "count_chars",
        "array_chunk",
        "array_slice",
        "class_implements",
        "extension_loaded",
        "phpversion",
        "get_loaded_extensions",
        "function_exists",
        "spl_autoload_extensions",
        "html_entity_decode",
    ] {
        let source = format!("<?php $f = $argc > 1 ? '{name}' : 'strlen'; echo $f('ab'), \"\\n\";");
        assert_eq!(compile_and_run(&source), "2\n", "{name}");
    }
}

/// A non-string literal name is converted as php converts it.
#[test]
fn test_a_non_string_name_is_converted() {
    assert_eq!(
        compile_and_run(
            "<?php var_dump(phpversion(1), extension_loaded(5), function_exists(7));",
        ),
        "bool(false)\nbool(false)\nbool(false)\n",
    );
}

/// `class_implements()` with a run-time autoload flag, the shape of maker-bundle's
/// `MakeAuthenticator`, which left that class out of the build.
#[test]
fn test_class_implements_takes_a_run_time_autoload_flag() {
    assert_eq!(
        compile_and_run(
            "<?php interface I {} class B implements I {} $x = \"1\"; var_dump((bool) class_implements(new B, $x));",
        ),
        "bool(true)\n",
    );
}
