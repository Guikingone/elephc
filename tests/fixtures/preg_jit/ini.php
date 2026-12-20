<?php
function probe() {
    $r = preg_match('/^(a+)+$/', str_repeat('a', 30) . 'b');
    return var_export($r, true) . ' ' . preg_last_error_msg();
}
var_dump(ini_get('pcre.jit'), ini_get('pcre.backtrack_limit'), ini_get('pcre.recursion_limit'));
echo probe(), "\n";
var_dump(ini_set('pcre.backtrack_limit', '100'));
var_dump(ini_get('pcre.backtrack_limit'));
echo probe(), "\n";
var_dump(preg_match('/b/', 'abc'));
var_dump(ini_set('pcre.backtrack_limit', '1000000'));
echo probe(), "\n";
var_dump(ini_set('pcre.backtrack_limit', '0x10'));
var_dump(ini_get('pcre.backtrack_limit'));
echo probe(), "\n";
ini_restore('pcre.backtrack_limit');
var_dump(ini_get('pcre.backtrack_limit'));
echo probe(), "\n";
var_dump(ini_set('pcre.backtrack_limit', '1k'));
var_dump(ini_get('pcre.backtrack_limit'));
echo probe(), "\n";
ini_restore('pcre.backtrack_limit');
// the jit switch: same results either way
var_dump(ini_set('pcre.jit', '0'));
var_dump(ini_get('pcre.jit'));
var_dump(preg_match('/(\d+)-(\w+)/', 'x 12-ab', $m), $m);
var_dump(preg_match_all('/\d/', 'a1b22c333'));
var_dump(ini_set('pcre.jit', 'on'));
var_dump(ini_get('pcre.jit'));
var_dump(preg_match('/(\d+)-(\w+)/', 'x 12-ab', $m), $m);
var_dump(ini_set('pcre.jit', 'off'));
var_dump(ini_get('pcre.jit'));
var_dump(preg_replace('/\s+/', ' ', "a  b \n c"));
var_dump(ini_set('pcre.recursion_limit', '50'));
var_dump(ini_get('pcre.recursion_limit'));
var_dump(preg_match('/^(?:(?:a|b)*c)*d/', str_repeat('ab', 40) . 'cd'));
ini_restore('pcre.recursion_limit');
ini_restore('pcre.jit');
var_dump(ini_get('pcre.jit'), ini_get('pcre.recursion_limit'));
$all = ini_get_all(null, false);
var_dump($all['pcre.jit'], $all['pcre.backtrack_limit'], $all['pcre.recursion_limit']);
var_dump(ini_get_all('pcre'));
var_dump(ini_get_all('pcre', false));
ini_set('pcre.jit', '0');
var_dump(ini_get_all('pcre')['pcre.jit']);
var_dump(array_key_exists('pcre.jit', ini_get_all('core', false)));
