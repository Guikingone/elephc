<?php
class Post {
    public function setP(
        int $n,
        DateTimeImmutable $p
    ): void {}
    public function a(array $x): void {}
    public static function st(DateTimeImmutable $p): void {}
}
class Row {
    public function setP(int $n, DateTimeImmutable $p): void {}
}
function fn1(DateTimeImmutable $p) {}
function t(callable $c) { try { $c(); } catch (TypeError $e) { $f = $e->getTrace()[0]; echo $e->getLine(), ' ', $f['class'] ?? '', $f['type'] ?? '', $f['function'], ':', $f['line'] ?? '-', ' ', count($f['args'] ?? []), ' ', explode(', called', $e->getMessage())[0], "\n"; } }
$p = new Post; $q = new Row; $n = $argc ? null : new DateTimeImmutable; $m = 'setP';
t(function () use ($p, $n) { $p->setP(1, $n); });
t(function () use ($q, $n, $m) { $q->$m(1, $n); });
t(function () use ($q, $n) { call_user_func([$q, 'setP'], 1, $n); });
t(function () use ($q, $n) { call_user_func_array([$q, 'setP'], [1, $n]); });
t(function () use ($p, $n) { $p->a($n); });
t(function () use ($n) { Post::st($n); });
t(function () use ($n) { fn1($n); });
t(function () use ($n) { $f = 'fn1'; $f($n); });
