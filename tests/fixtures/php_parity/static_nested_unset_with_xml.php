<?php
class K { private static array $rt = [];
 function set(string $c, string $m) { self::$rt[$c][$m] = [$m.'t', $m.'d', $c, __FILE__]; }
 function chk(string $c, string $r) { self::$rt[$c] = [];
   foreach (['getIterator' => '\\Traversable'] as $method => $rty) { self::$rt[$c] += [$method => [$rty, str_starts_with($rty, '?') ? substr($rty, 1).'|null' : $rty, $c, '']]; }
   echo count(self::$rt[$c]), "\n";
   for ($i = 0; $i < 25; $i++) { $m = $r.$i; $this->set($c, $m); if ($i % 7 == 6) { unset(self::$rt[$c][$m]); } echo implode(',', array_keys(self::$rt[$c])), "\n"; } }
 }
$k = new K; $n = $argc > 0 ? 'A' : ''; $k->chk($n, 'mm'); $k->chk($n.'2', 'z');
if ($argc > 5) { $x = simplexml_load_string("<a/>"); echo $x->b["c"]; }
