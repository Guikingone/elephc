<?php
trait T { static $t = ['a' => 1];
  static function put(string $m) { self::$$m['k'] = 1; static::$$m[] = 2; self::$$m['d']['e'][] = 3; } }
class A { use T; static $own = [9]; }
class B extends A { static $sub = ['s' => 1]; static $own = ['o'];
  static function go(string $m) { static::$$m['k'] = 1; parent::$$m['p'] = 2; } }
class C2 extends B { static $deep = ['z' => 0]; static $own = ['c']; }
A::put('t'); A::put('own'); echo json_encode([A::$t, A::$own, B::$own]), "\n";
B::go('own'); C2::go('own'); echo json_encode([A::$own, B::$own, C2::$own]), "\n";
B::put('own'); echo json_encode([A::$own, B::$own]), "\n";
function g(string $m) { return (A::$$m = [str_repeat('q', 2)]); }
echo json_encode(g('t')), json_encode(A::$t), "\n";
foreach (['x', 'y'] as A::$t['it']) echo json_encode(A::$t), "\n";
echo json_encode([isset(A::${'nope'}), isset(A::${'t'}[0]), A::${'t'}['zz'] ?? 'def']), "\n";
