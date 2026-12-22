<?php
// Regenerates tests/codegen/strtotime_timelib_table.rs: the corpus strings and php -n's answers
// for them (UTC / Europe/Paris, fixed base) so the codegen test compares byte for byte.
// Usage: php -n crates/elephc-tz/data/strtotime/generate_codegen.php > tests/codegen/strtotime_timelib_table.rs
$corpus = array_values(array_filter(array_map('rtrim', file(__DIR__ . '/corpus.txt')), fn($l) => $l !== ''));
$base = 1700000000;
$zones = ['UTC', 'Europe/Paris'];
$php = "";
$expect = "";
foreach ($zones as $z) {
    date_default_timezone_set($z);
    foreach ($corpus as $s) {
        $r = strtotime($s, $base);
        $expect .= $z . '|' . $s . '|' . ($r === false ? 'false' : $r) . "\n";
    }
}
$list = '';
foreach ($corpus as $s) {
    $list .= "    '" . str_replace(['\\', "'"], ['\\\\', "\\'"], $s) . "',\n";
}
echo "//! Purpose:\n//! Generated table for the strtotime codegen test: corpus strings and PHP's answers.\n//!\n";
echo "//! Called from:\n//! - `tests/codegen/strtotime_timelib.rs`.\n//!\n";
echo "//! Key details:\n//! - Regenerate with `php -n crates/elephc-tz/data/strtotime/generate_codegen.php`; never edit by hand.\n\n";
echo "/// PHP source that prints `zone|string|result` for every corpus string under UTC and Europe/Paris.\n";
echo "pub(super) const PROGRAM: &str = r#\"<?php\n\$list = [\n" . str_replace('"#', '"\#', $list) . "];\n";
echo "foreach (['UTC', 'Europe/Paris'] as \$z) {\n    date_default_timezone_set(\$z);\n    foreach (\$list as \$s) {\n        \$r = strtotime(\$s, $base);\n        echo \$z, '|', \$s, '|', \$r === false ? 'false' : \$r, \"\\n\";\n    }\n}\n\"#;\n\n";
echo "/// PHP's (`php -n`) output for [`PROGRAM`].\n";
echo "pub(super) const EXPECTED: &str = r####\"" . $expect . "\"####;\n";
