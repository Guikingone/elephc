<?php
class U { public $a = 1; public int $b = 2; public $s = 'x'; }
$r = function ($u) { $x = &$u->a; $x = 9; $y = &$u->b; $y = 3; return $u->a; }; $u = new U; echo $r($u);
$v = new U; unset($v->a); var_dump($v); var_dump((array) $v); print_r($v); unset($v->b, $v->s); var_dump($v); var_dump((array) $v); print_r($v); echo count(get_object_vars($v)), json_encode($v), serialize($v); var_export($v);
