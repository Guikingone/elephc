<?php
class X extends Exception { function __destruct() { echo "D"; } }
function mk(): mixed { return new X('x'); }
function f1(): void { $e = mk(); if ($e instanceof \Throwable) throw $e; }
function f2(): void { $e = mk(); throw $e; }
function f3(mixed $e): void { if ($e instanceof \Throwable) { throw $e; } }
function f4(mixed $e): void { if ($e instanceof X) { throw $e; } }
function t(int $n) { try { if ($n == 1) f1(); if ($n == 2) f2(); if ($n == 3) f3(mk()); if ($n == 4) f4(mk()); } catch (Throwable $e) {} $e = null; echo $n, "\n"; }
t(1); t(2); t(3); t(4);
