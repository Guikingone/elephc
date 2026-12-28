<?php
class A { public $n = 'A'; function who() { return 'A'; } } class B { public $z = 1; public $n = 'B'; function who() { return 'B'; } } class C extends A { function who() { return 'C'; } }
class M {
public static function f($c) { if ($c > 1) { $o = new A; } else { $o = new B; } echo $o instanceof B ? 'y' : 'n', $o->who(), $o->n, "\n"; }
public static function g($c) { if ($c > 1) { $o = new A; } else { $o = new C; } echo $o instanceof C ? 'y' : 'n', $o->who(), $o->n, "\n"; }
public static function h(A $o) { $x = null; if (!$o instanceof C) { $x = 1; } else { $x = 2; } $m = $o->n; if ($o instanceof C) { $m = 'c'.$m; } elseif ($o instanceof A) { $m = 'a'.$m; } echo $x, $m, "\n"; }
public static function i(object $o) { $x = null; if ($o instanceof A) { $x = 1; } elseif ($o instanceof B) { $x = 2; } echo $o instanceof A ? 'A' : '-', $o instanceof B ? 'B' : '-', $x, "\n"; }
public static function j(A $o) { while (true) { if ($o instanceof C) { break; } $o = new C; } echo $o->who(); do { if (!$o instanceof C) { $k = 1; } else { $k = 2; } } while (false); echo $k, $o instanceof C ? 'C' : 'x', "\n"; }
public static function k(A $o) { $r = $o instanceof C ? 1 : 2; $s = match (true) { $o instanceof C => 'C', default => 'd' }; if ($o instanceof C && $r) { $r = 5; } echo $r, $s, $o instanceof C ? 'C' : 'x', "\n"; }
}
foreach ([1, 2] as $c) { M::f($c); M::g($c); } M::h(new A); M::h(new C); M::i(new A); M::i(new B); M::i(new stdClass); M::j(new A); M::k(new A); M::k(new C);
