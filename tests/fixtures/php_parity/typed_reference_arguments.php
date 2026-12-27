<?php
class A { public int $id = 1; public array $l = []; public ?A $o = null; }
function f(A $a) { $r = &$a->l; try { $r = 3; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
f(new A);
function g(A $a) { $r = &$a->o; try { $r = 3; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
g(new A);
