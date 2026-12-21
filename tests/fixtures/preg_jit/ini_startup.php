<?php
var_dump(ini_get('pcre.jit'), ini_get('pcre.backtrack_limit'), ini_get('pcre.recursion_limit'));
var_dump(preg_match('/^(a+)+$/', str_repeat('a', 30) . 'b'), preg_last_error_msg());
var_dump(preg_match('/(\d+)/', 'ab 42', $m), $m[1]);
ini_set('pcre.backtrack_limit', '1000000');
var_dump(preg_match('/^(a+)+$/', str_repeat('a', 30) . 'b'), preg_last_error_msg());
ini_restore('pcre.backtrack_limit');
var_dump(ini_get('pcre.backtrack_limit'));
var_dump(preg_match('/^(a+)+$/', str_repeat('a', 30) . 'b'), preg_last_error_msg());
