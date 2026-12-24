//! Purpose:
//! Heap-debug regressions for the run-time null split of nullable builtin scalar arguments.
//!
//! Called from:
//! - `cargo test` through the runtime GC integration module.
//!
//! Key details:
//! - The split binds the argument boxed and converts it inside the non-null arm, while the call
//!   releases it after the merge: the conversion must not release it too.
//! - Expected output is what `php -n` prints for the same program.

use crate::support::compile_and_run_with_heap_debug;

/// Verifies boxed string, float, bool, int and null arguments of nullable `int`, `float` and
/// `bool` builtin parameters, from a local, a property, an array element and a call result, in a
/// loop: same output as php, and no double release or leak.
#[test]
fn test_boxed_nullable_builtin_scalars_are_released_once() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
date_default_timezone_set("UTC");
error_reporting(E_ALL & ~E_DEPRECATED);
umask(0022);
file_put_contents("probe.txt", "abcdefgh");
function src($k) { $v = ["2", 2.0, true, 2, null]; return $v[$k]; }
class H { public $p; }
$vals = ["2", 2.0, true, 2, null];
for ($i = 0; $i < 3; $i++) {
    foreach ($vals as $k => $v) {
        $local = $vals[$k]; $h = new H; $h->p = $vals[$k]; $arr = ["k" => $vals[$k]];
        echo substr("abcdef", 1, $local), ",", substr("abcdef", 1, $h->p), ",", substr("abcdef", 1, $arr["k"]), ",", substr("abcdef", 1, src($k)), " ";
        echo substr_count("aaaaaa", "a", 1, $local), substr_count("aaaaaa", "a", 1, $h->p), substr_count("aaaaaa", "a", 1, $arr["k"]), substr_count("aaaaaa", "a", 1, src($k)), " ";
        $list = [1, 2, 3, 4];
        echo count(array_slice($list, 1, $local)), count(array_slice($list, 1, $h->p)), count(array_slice($list, 1, $arr["k"])), count(array_slice($list, 1, src($k))), " ";
        $a = $list; array_splice($a, 1, $local); echo count($a);
        $a = $list; array_splice($a, 1, $h->p); echo count($a);
        $a = $list; array_splice($a, 1, $arr["k"]); echo count($a);
        $a = $list; array_splice($a, 1, src($k)); echo count($a), " ";
        foreach ([$local, $h->p, $arr["k"], src($k)] as $f) { echo $f === null ? "n" : gmdate("H:i:s", gmmktime(1, $f, $f, 4, 5, 2020)), " "; }
        echo gmdate("H:i:s", gmmktime(1, $local, $h->p, 4, 5, 2020)) === "" ? "x" : "", $local === null ? "n" : gmdate("H:i:s", gmmktime(1, $local, $h->p, 4, 5, 2020)), " ";
        echo $local === null ? "n" : mktime(1, $arr["k"], src($k), 4, 5, 2020), " ";
        echo $local === null ? "n" : gmdate("H:i:s", $local), $h->p === null ? "n" : gmdate("H:i:s", $h->p), $arr["k"] === null ? "n" : date("H:i:s", $arr["k"]), src($k) === null ? "n" : date("H:i:s", src($k)), " ";
        echo $local === null ? "n" : strtotime("+1 day", $local), " ", $h->p === null ? "n" : strtotime("+1 day", $h->p), " ";
        echo strtotime("2020-01-01", $arr["k"]), " ", strtotime("2020-01-01", src($k)), " ";
        echo localtime($local ?? 3)[0], localtime($h->p)[5] > 0 ? "y" : "0", " ";
        $fh = fopen("php://memory", "w+");
        fwrite($fh, "abcdefgh", $local); fwrite($fh, "-"); fputs($fh, "abcdefgh", $h->p); fwrite($fh, "-"); fwrite($fh, "ijkl", $arr["k"]); fwrite($fh, "-"); fwrite($fh, "mnop", src($k));
        rewind($fh);
        echo stream_get_contents($fh), " "; rewind($fh);
        echo fgets($fh, $local), ",", strlen(fgets($fh, $h->p)), " ";
        fclose($fh);
        echo file_get_contents("probe.txt", false, null, 0, $local) === "" ? "e" : strlen(file_get_contents("probe.txt", false, null, 0, $local)), ",", strlen(file_get_contents("probe.txt", false, null, 0, $h->p ?? 3)), " ";
        var_export(json_decode('{"a":1}', $local)); var_export(json_decode('{"a":1}', $h->p)); var_export(json_decode('{"a":1}', src($k)));
        $old = umask(); umask($local); echo umask($old), " ";
        foreach ([$local, $h->p, $arr["k"], src($k)] as $f) { echo gmdate("Y", $f) > 1969 ? "d" : "?"; }
        echo " ", $local === null ? "n" : date_sunrise(1000000000, 1, $local, 4.0), $h->p === null ? "n" : date_sunrise(1000000000, 1, $h->p, 4.0), src($k) === null ? "n" : date_sunrise(1000000000, 1, src($k), 4.0);
        echo "\n";
    }
}
unlink("probe.txt");
"#,
    );
    assert!(out.success, "stderr: {}", out.stderr);
    assert_eq!(out.stdout, include_str!("nullable_builtin_scalar_owners.exp"));
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Verifies the reported `gmmktime()` loop followed by a `mktime()` call over a boxed string: the
/// freed-twice box had corrupted a later `gmdate()` result.
#[test]
fn test_boxed_mktime_fields_in_a_loop_keep_their_results() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
date_default_timezone_set("UTC"); $n = $argc > 5 ? 1 : null; $mix = [null, 3, "4", 2.0, true];
foreach ($mix as $m) { $t = gmmktime(1, $m, $m, 4, 5, 2020); echo $m === null ? "now" : gmdate("H:i:s", $t), " "; } echo "\n";
try { mktime($argc > 5 ? 1 : "abc", $n); } catch (TypeError $e) { echo "caught", "\n"; }
"#,
    );
    assert!(out.success, "stderr: {}", out.stderr);
    assert!(out.stdout.starts_with("now 01:03:03 01:04:04 01:02:02 01:01:01 \n"), "stdout: {:?}", out.stdout);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
