<?php
function t($f, ...$a) { try { echo $f, ': ', json_encode($f(...$a)), "\n"; } catch (Throwable $e) { echo $f, ' ', get_class($e), ': ', $e->getMessage(), "\n"; } }
$m = ['array_merge_recursive', 'array_intersect', 'array_keys', 'sscanf', 'max', 'min', 'preg_replace', 'pow', 'array_reverse', 'array_map', 'range', 'class_implements', 'array_combine', 'array_fill_keys', 'str_replace', 'round', 'intdiv', 'array_slice', 'array_unique', 'array_search', 'implode', 'explode', 'array_diff_key', 'array_column', 'array_pad', 'abs', 'array_sum', 'array_product'];
t($m[0], ['a' => [1], 'b' => 2], ['a' => [3], 'b' => 4]);
t($m[0]);
t($m[1], [1, 2, 3], [2, 3, 4]);
t($m[1], ['x' => 'a', 'y' => 'b'], ['b']);
t($m[2], ['x' => 1, 'y' => 2]);
t($m[2], ['x' => 1, 'y' => 2, 'z' => 1], 1);
t($m[2]);
t($m[3], "age: 25", "age: %d");
t($m[4], 1, 2.5); t($m[4], [1, 7, 3]); t($m[4], 'a', 'b'); t($m[5], 1, 0.5); t($m[5], [3, 1.5]);
t($m[6], '/a/', 'b', ['x' => 'aa', 'y' => 'ca']); t($m[6], '/a/', 'b', 'banana'); t($m[6], ['/a/', '/b/'], ['b', 'c'], 'ab', 1);
t($m[7], 2, 3); t($m[7], 2, -1); t($m[7], 2.0, 3);
t($m[8], ['a', 'b']); t($m[8], ['x' => 1, 2, 3], true); t($m[8], [1, 2]);
t($m[9], null, [1, 2], ['a', 'b']); t($m[9], fn($x) => $x * 2, ['k' => 1]);
t($m[10], 'a', 'e'); t($m[10], 0, 1, 0.5); t($m[10], 1, 5, 2); t($m[10], 5, 1);
t($m[12], ['a', 'b'], [1, 2]); t($m[13], ['a', 'b'], 0);
t($m[14], ['a', 'b'], 'x', 'abc'); t($m[14], 'a', 'x', ['k' => 'aa']);
t($m[15], 2.5); t($m[15], 1234.567, -2); t($m[16], 7, 2); t($m[16], 1, 0);
t($m[17], ['a' => 1, 5 => 2, 3], 1); t($m[17], [1, 2, 3], 1, 1, true); t($m[18], [1, '1', 2, 2.0]);
t($m[19], '1', [0, 1]); t($m[19], 'z', ['a']); t($m[20], ',', [1, 2.5, true]); t($m[21], ',', 'a,b,c', 2);
t($m[22], ['a' => 1, 'b' => 2], ['a' => 9]); t($m[23], [['id' => 1, 'n' => 'x'], ['id' => 2, 'n' => 'y']], 'n', 'id');
t($m[24], [1], 3, 0); t($m[25], -5); t($m[25], -5.5); t($m[26], [1, 2.5]); t($m[27], ['2', 3]);
