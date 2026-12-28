<?php
class M { public string $name = ''; function __construct($n) { $this->name = $n; } }
class N { public string $class = 'n'; public int $name = 3; }
class K { private static array $rt = []; public static $u = [];
 static function go(string $c, array $ms) { self::$rt[$c] = ['x' => 'a'.$c, 'y' => 'b'.$c, 'z' => 'c']; self::$u[$c] = ['x' => 'a'.$c, 'y' => 'b'.$c, 'z' => 'c'];
  $copy = self::$rt;
  foreach ($ms as $m) { unset(self::$rt[$c][$m->name]); echo count(self::$rt[$c]), "\n"; unset(self::$u[$c][$m->name]);  echo count(self::$u[$c]), "\n"; }
  var_dump(self::$rt, $copy, self::$u); } }
K::go($argc > 0 ? 'A' : '', [new M('x'), new N, new M('y')]); K::go('B', [new M('q'), new M('z')]);
if ($argc > 5) { $x = simplexml_load_string("<a/>"); echo $x->b["c"]; }
