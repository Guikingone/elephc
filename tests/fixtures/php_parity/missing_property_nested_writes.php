<?php
class D { public $a; }
$o = new stdClass; $o->zz['x'][] = 3; $p = new stdClass; $p->zz['k'] ??= 4; $q = new stdClass; $q->yy['k']['l'] ??= 4; var_dump(isset($q->nn->x), $q->nn['a']['b'] ?? 1, empty($q->nn->x));
$n = $argc ? 'rr' : 'x'; var_dump(isset($q->$n->x), $q->$n['a']['b'] ?? 1, empty($q->$n->x), $q->$n->x ?? 2, isset($q->$n['a']), $q->$n->y['k'] ?? 3); $q->$n['k']['l'] ??= 4; $n .= 'z'; $q->$n['k'] ??= 4; $n .= 'z'; $q->$n['k'][] = 5; echo json_encode([$o, $p, $q]);
$q = new stdClass;
$q->xx['k']['m'] = 4;
$q->a1['x'][] = 3;
$q->a2['k']['l'] ??= 4;
function wr($q) { $q->xy['k']['m'] = 4; } wr($q);
echo json_encode($q);
