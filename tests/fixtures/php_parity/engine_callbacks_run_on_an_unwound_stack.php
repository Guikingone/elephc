<?php
class D { function __construct(public $n) {} function __destruct() { echo "~{$this->n}\n"; } }
function frames(Throwable $e) {
    foreach ($e->getTrace() as $f) echo isset($f['file']) ? 'file' : '[internal]', ' ', isset($f['line']) ? 'line' : '-', ' ', strtok($f['function'], ':'), "\n";
}
function thrower() { $o = new D('local'); throw new Exception('x'); }
$g = new D('global');
set_exception_handler(function ($e) { echo 'handler ', $GLOBALS['g']->n, "\n"; frames($e); echo "--\n"; frames(new Exception); });
register_shutdown_function(function () { echo "shutdown\n"; frames(new Exception); exit(0); });
thrower();
