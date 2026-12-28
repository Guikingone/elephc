<?php
class S1 { function __toString() { return 'obj'; } }
function put(string $t, mixed $d, int $f = 0) { try { var_dump(file_put_contents($t, $d, $f)); var_dump(file_get_contents($t)); } catch (Throwable $e) { echo get_class($e), $e->getMessage(), "\n"; } }
$t = tempnam(sys_get_temp_dir(), 'fp');
put($t, ['a', 1, 2.5, true, null, new S1]); put($t, 'str'); put($t, 12); put($t, new S1, FILE_APPEND); put($t, null); put($t, ['k' => 'v', 'x' => 'y']);
$h = fopen('php://memory', 'w+'); fwrite($h, 'from stream'); rewind($h); put($t, $h); put($t, []); put($t, new stdClass);
unlink($t);
