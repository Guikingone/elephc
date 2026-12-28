<?php
class O { public iterable $it = [1]; public ?iterable $n = null; public iterable $o; protected iterable $p = ['q' => 2];
 function all() { return get_object_vars($this); } }
$o = new O; $o->o = [5];
echo "A\n"; print_r($o);
echo "B\n"; var_export($o); echo "\n";
echo "C\n"; echo json_encode($o), "\n";
echo "D\n"; print_r((array) $o);
echo "E\n"; print_r($o->all());
echo "F\n"; foreach ($o as $k => $v) { echo $k, gettype($v), "\n"; }
echo "G\n"; echo serialize($o), "\n";
$k = $argc ? 'it' : 'x'; echo "H\n"; var_dump($o->$k);
echo "I\n"; $c = clone $o; $c->it[] = 4; print_r($c); print_r($o);
echo "J\n"; var_dump($o == $c, $o == clone $o);
echo "K\n"; $r = new ReflectionProperty('O', 'it'); print_r($r->getValue($o));
echo "L\n"; var_dump($o);
