<?php
function box(string $f, mixed ...$a) { try { $r = $f(...$a); return is_resource($r) ? 'res' : var_export($r, true); } catch (Throwable $e) { return get_class($e).': '.$e->getMessage(); } }
$d = sys_get_temp_dir().'/pw-'.getmypid(); $t = "$d/a.txt";
echo box('mkdir', $d, 0777, true, null), "\n", box('mkdir', $d.'/x', 0755), "\n";
echo box('file_put_contents', $t, "hello world\n"), box('file_put_contents', $t, "more\n", FILE_APPEND), box('file_put_contents', $t, ['a', 'b'], FILE_APPEND | LOCK_EX, null), "\n";
echo box('file_get_contents', $t), "\n", box('file_get_contents', $t, false, null, 6), "\n", box('file_get_contents', $t, false, null, 0, 5), "\n";
echo box('fopen', $t, 'r'), box('fopen', $t, 'r', false), box('fopen', $t, 'a', false, stream_context_create()), "\n";
echo box('fopen', $t), "\n", box('fopen', $t, 'r', false, null, 5), "\n", box('unlink'), "\n", box('rename', $t), "\n";
echo box('rename', $t, $t.'2', stream_context_create()), box('rename', $t.'2', $t), "\n";
echo box('unlink', $t, stream_context_create()), box('rmdir', $d.'/x', stream_context_create()), box('rmdir', $d), "\n";
echo box('count', [1, [2, 3]], COUNT_RECURSIVE), box('count', [1, [2, 3]]), box('count', 5), "\n";
echo box('array_chunk', ['a' => 1, 'b' => 2, 'c' => 3], 2, true), box('array_chunk', [1, 2, 3], 2), "\n";
echo box('array_chunk', [1], 0), "\n";
$h = fopen('php://memory', 'w+'); echo box('fclose', $h), "\n";
