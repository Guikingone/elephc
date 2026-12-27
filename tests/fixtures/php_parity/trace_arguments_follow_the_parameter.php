<?php
// A trace lists the value a parameter has when the trace is taken, not the one it was called with.
class F {
    public function submit(mixed $data, bool $clear = true) {
        if (is_array($data)) { unset($data['_token']); }
        throw new LogicException('x');
    }
    public function sum(int $n, string $s, ?array $l = null) {
        $n += 5; $s .= '!'; $l[] = 3;
        throw new LogicException('y');
    }
    public function gone($a, $b) { unset($a); $b = null; throw new LogicException('z'); }
    public function bt(string $p, array $q) { $p = strtoupper($p); $q = []; return debug_backtrace()[0]['args']; }
}
function plain(array $rows, $k) { foreach ($rows as $k => $row) { if ($k === 1) { inner($k); } } }
function inner($v) { $v = $v * 10; throw new LogicException('in'); }
$f = new F;
foreach ([fn () => $f->submit(['_token' => 'a']), fn () => $f->submit(['_token' => 'a', 'b' => 1], false), fn () => $f->sum(1, 'q'), fn () => $f->gone(1, 2), fn () => plain([7, 8], 'k')] as $call) {
    try { $call(); } catch (LogicException $e) { echo str_replace(__FILE__, 'F', $e->getTraceAsString()), "\n"; }
}
var_dump($f->bt('abc', [1]));
