<?php
interface Sums { public function f(int $x, int ...$rest): int; }
enum Counted implements Sums {
    case A;
    public function f(int $x = 1, int ...$rest): int { echo func_num_args(), ':'; foreach ($rest as $k => $v) { echo $k, '=', $v, ' '; $x += $v; } return $x; }
}
function direct(Sums $s, int $n): int { return $s->f($n) + $s->f($n, 2, 3); }
echo direct(Counted::A, $argc), "\n";
