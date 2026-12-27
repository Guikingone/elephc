<?php
interface Sums { public function f(int $x, int ...$rest): int; }
enum Counted implements Sums {
    case A;
    public function f(int $x = 1, int ...$rest): int { echo func_num_args(), ':'; foreach ($rest as $k => $v) { echo $k, '=', $v, ' '; $x += $v; } return $x; }
}
enum Listed implements Sums {
    case A;
    public function f(int $x, int ...$rest): int { echo count(func_get_args()), ':'; return $x + array_sum($rest); }
}
function direct(Sums $s, int $n): int { return $s->f($n, 2, 3); }
function unpacked(Sums $s, array $args): int { return $s->f(...$args); }
foreach ([Counted::A, Listed::A] as $s) {
    echo direct($s, $argc), "\n", unpacked($s, [1, 2, 4]), "\n", unpacked($s, [5]), "\n";
}
echo unpacked(Counted::A, [1, 2, 'extra' => 3]), "\n";
