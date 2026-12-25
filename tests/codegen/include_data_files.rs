//! Purpose:
//! A file that only returns a literal and is written after the build (Symfony's secrets vault)
//! can be included: it is read, never executed.
//!
//! Called from:
//! - `cargo test` through Rust's test harness (`codegen_tests_ext`).
//!
//! Key details:
//! - The first test expects `php -n`'s output; the second what the reader refuses, which php would run.

use crate::support::*;

/// Vault-style set, list, reveal, rotate and remove over files written during the run, with a
/// binary 32-byte key, every literal form, `@`, and a file rewritten between two includes.
#[test]
fn test_include_reads_literal_data_files_written_at_run_time() {
    let out = compile_and_run(
        r#"<?php
$dir = sys_get_temp_dir() . '/elephc_vault_' . getmypid();
@mkdir($dir);
function store(string $file, mixed $value): void { file_put_contents($file, "<?php // " . basename($file) . "\n\nreturn " . var_export($value, true) . ";\n"); }
$key = '';
for ($i = 0; $i < 32; $i++) $key .= chr(($i * 41) % 256);
$key[1] = "\0"; $key[2] = "?"; $key[3] = ">"; $key[4] = "\xff";
store("$dir/a.php", $key);
$read = include "$dir/a.php";
echo strlen($read), " ", $read === $key ? "same" : "differs", "\n";
store("$dir/list.php", ['B' => null, 'A' => null]);
$list = require "$dir/list.php";
ksort($list);
echo json_encode($list), "\n";
store("$dir/a.php", "rotated");
echo include "$dir/a.php", "\n";
unlink("$dir/a.php");
var_dump(@include "$dir/a.php");
file_put_contents("$dir/forms.php", <<<'PHP'
<?php /* block */ declare(strict_types=1);
return array(
    '5' => 1, true => 2, '05' => 3, -7 => 4, 5, 5 => 6, # hash
    'hex' => "\x41\101\u{263a}\q\$x", 'sq' => 'a\'b\\c\n', 'cat' => "a" . 1 . 'b',
    'nums' => [0x1F, 0b11, 017, 1_000, -9223372036854775808, 1.5e3, -0.0, 0.1],
    'flags' => [TRUE, False, NULL, [], ],
);
PHP);
var_export(include "$dir/forms.php");
echo "\n";
unlink("$dir/list.php"); unlink("$dir/forms.php"); rmdir($dir);
"#,
    );
    assert_eq!(
        out,
        r#"32 same
{"A":null,"B":null}
rotated
bool(false)
array (
  5 => 6,
  1 => 2,
  '05' => 3,
  -7 => 4,
  6 => 5,
  'hex' => 'AA☺\\q$x',
  'sq' => 'a\'b\\c\\n',
  'cat' => 'a1b',
  'nums' => 
  array (
    0 => 31,
    1 => 3,
    2 => 15,
    3 => 1000,
    4 => -9.223372036854776E+18,
    5 => 1500.0,
    6 => -0.0,
    7 => 0.1,
  ),
  'flags' => 
  array (
    0 => true,
    1 => false,
    2 => NULL,
    3 => 
    array (
    ),
  ),
)
"#
    );
}

/// What the reader refuses fails as a file that does not exist would, and `_once` keeps no
/// record of data files.
#[test]
fn test_include_refuses_data_files_outside_the_literal_grammar() {
    let out = compile_and_run(
        r#"<?php
$dir = sys_get_temp_dir() . '/elephc_refused_' . getmypid();
@mkdir($dir);
$names = [];
foreach (['return PHP_VERSION;', 'return strlen("a");', 'return [1', 'echo 1; return 2;', 'return "a$x";'] as $i => $body) {
    file_put_contents($names[] = "$dir/$i.php", "<?php\n$body\n");
}
foreach ($names as $name) { echo (@include $name) === false ? "refused " : "read "; unlink($name); }
echo "\n";
rmdir($dir);
"#,
    );
    assert_eq!(out, "refused refused refused refused refused \n");
}
