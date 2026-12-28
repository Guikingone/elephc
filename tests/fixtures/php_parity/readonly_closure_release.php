<?php
// typed readonly properties initialised from parameters of the exact type
class Q { public int $n = 0; function __destruct() { echo "~Q\n"; } }
final class R1 { function __construct(private readonly \Closure $a) {} function a() { return $this->a; } }
final class R2 { function __construct(private readonly Q $a) {} }
final class R3 { function __construct(private readonly array $a) {} }
final class R4 { function __construct(private readonly string $a) {} }
final class R5 { private readonly \Closure $a; function __construct(callable $a) { $this->a = $a(...); } }
final class R6 { private readonly \Closure $a; function __construct(\Closure $a) { $this->a = $a; } }
final class R7 { private \Closure $a; function __construct(callable $a) { $this->a = $a; } }
function id() { return spl_object_id(new stdClass); }
function many($t, callable $f) { $f(); $f(); $a = id(); for ($i = 0; $i < 50; $i++) $f(); echo $t, ' ', $a === id() ? 'same' : 'grows', "\n"; }
many('R1', function () { new R1(function () { return 1; }); });
many('R1b', function () { $q = [1]; $c = function () use ($q) { return $q; }; $r = new R1($c); ($r->a())(); });
many('R3', function () { new R3([new stdClass]); });
many('R4', function () { new R4(str_repeat('a', 30)); });
many('R5', function () { new R5(function () { return 1; }); });
many('R6', function () { new R6(function () { return 1; }); });
many('R7', function () { new R7(function () { return 1; }); });
new R2(new Q); echo "end\n";
