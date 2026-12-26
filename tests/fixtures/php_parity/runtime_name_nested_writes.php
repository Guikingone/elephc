<?php
class D { public $l = []; public array $t = []; public ?array $q = null; }
function w($o, $n) { $o->$n['a'] = 3; $o->$n['b']['c'] = 4; return $o; } 
echo json_encode(w(new D, 'l')), json_encode(w(new D, 't')), json_encode(w(new D, 'q')), "\n";
function wd(D $o, string $n) { $o->$n['a'] = 3; $o->$n['b']['c'] = 4; return $o; } echo json_encode(wd(new D, 'l')), json_encode(wd(new D, 't')), "\n";
function a2($o, $n) { $o->$n['x'][] = 3; return $o; } echo json_encode(a2(new D, 'l')), json_encode(a2(new D, 't')), json_encode(a2(new stdClass, 't')), "\n";
