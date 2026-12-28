<?php
class K { private static array $rt = []; public static $u = [];
 static function go(string $c, $k) { self::$rt[$c] = [1 => 'a'.$c, 2 => 'b'.$c, 3 => 'c']; self::$u[$c] = [1 => 'a'.$c, 2 => 'b'.$c, 3 => 'c'];
  $copy = self::$rt;
  for ($i = 1; $i < 3; $i++) { unset(self::$rt[$c][$i + 0.5]); unset(self::$u[$c][$i + 0.5]); echo count(self::$rt[$c]), count(self::$u[$c]), "\n"; }
  unset(self::$rt[$c][null]); unset(self::$rt['none'][1.5]);
  var_dump(self::$rt, $copy, self::$u); } }
error_reporting(E_ALL & ~E_DEPRECATED);
K::go($argc > 0 ? 'A' : '', 1); K::go('B', 2);
if ($argc > 5) { $x = simplexml_load_string("<a/>"); echo $x->b["c"]; }
