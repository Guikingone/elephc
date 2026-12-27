<?php
class D { public $o; function __construct(public $n) {} function __destruct() { echo "~{$this->n}\n"; foreach ((new Exception)->getTrace() as $f) echo isset($f['file']) ? 'file ' : '[internal] ', $f['function'], "\n"; } }
function q($m) { static $s; $s = new D('static'); $l = new D('local'); if ($m) { try { exit; } finally { echo "never\n"; } } }
register_shutdown_function(function () { echo "shutdown\n"; });
$a = new D('a'); $b = new D('b'); $c = new D('c');
$a->o = new D('a.o'); $z = $b; $k = [new D('in array')];
q($argc);
