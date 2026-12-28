<?php
class D { function __construct(public string $n, public bool $t) {} function __destruct() { echo "d{$this->n}\n"; if ($this->t) throw new Exception("from {$this->n}"); } }
function gen() { $d = new D('gen', true); try { yield 1; exit(4); } finally { echo "genfin\n"; } }
function g() { $l = new D('l', false); try { foreach (gen() as $x) echo $x, "\n"; } catch (Exception $e) { echo "c1 ", $e->getMessage(), "\n"; } echo "g after\n"; $m = new D('m', true); try { array_map(function ($x) { exit(5); }, [1]); } finally { echo "never\n"; } }
function f() { $o = new D('o', false); try { g(); } catch (Throwable $e) { echo "caught ", $e->getMessage(), "\n"; } echo "after\n"; $z = new D('z', false); try { throw new Exception('q'); } finally { exit(6); } }
register_shutdown_function(function () { echo "sd\n"; });
f(); echo "end\n";
