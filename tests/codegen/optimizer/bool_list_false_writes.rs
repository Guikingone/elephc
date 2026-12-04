//! Purpose:
//! Regression coverage for bool lists that later receive a `false` literal.
//!
//! Called from:
//! - The focused optimizer codegen integration suite.
//!
//! Key details:
//! - `false` is a bool value, so `$a[0] = false;` after `$a[$i] = true;` keeps the raw bool
//!   slots instead of widening the list to boxed `mixed` elements (the sieve shape).

use super::*;

/// The sieve shape stores bools in place and prints the same result as PHP.
#[test]
fn test_false_literal_write_keeps_bool_list_unboxed() {
    let source = r#"<?php
$n = 30;
$is = [];
for ($i = 0; $i <= $n; $i++) { $is[$i] = true; }
$is[0] = false;
$is[1] = false;
$count = 0;
for ($i = 2; $i <= $n; $i++) {
    if ($is[$i]) {
        $count++;
        for ($j = $i + $i; $j <= $n; $j += $i) { $is[$j] = false; }
    }
}
echo $count, "\n";
var_dump($is[0], $is[2], $is[4]);
"#;
    let dir = make_cli_test_dir("elephc_bool_list_false_writes");
    let path = dir.join("main.php");
    fs::write(&path, source).unwrap();
    let output = elephc_cli_command(&dir).arg("--emit-asm").arg(&path).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let asm = fs::read_to_string(path.with_extension("s")).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(!asm.contains("call __rt_array_set_mixed_key"), "bool list was boxed");
    assert_eq!(compile_and_run(source), "10\nbool(false)\nbool(true)\nbool(false)\n");
}
