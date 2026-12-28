<?php
class D { function __destruct() { echo "d\n"; throw new Exception("from f"); } }
$f = new Fiber(function () { $d = new D; exit(2); });
function r($f) { try { $f->start(); } catch (Exception $e) { echo "c ", $e->getMessage(), "\n"; } echo "on\n"; }
r($f);
