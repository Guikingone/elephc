<?php
class D { function __construct(public $n) {} function __destruct() { echo "~{$this->n}\n"; if ($this->n == 'b') exit(0); } }
$a = new D('a'); $b = new D('b'); $c = new D('c');
echo "end\n";
