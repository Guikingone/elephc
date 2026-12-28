<?php
class D { function __construct(public string $n) {} function __destruct() { echo "d{$this->n}\n"; throw new Exception("from destruct {$this->n}"); } }
function g() { $d = new D('in'); exit(3); }
function f() { try { g(); } catch (Throwable $e) { echo "caught ", $e->getMessage(), "\n"; } echo "after\n"; }
f(); echo "end\n";
