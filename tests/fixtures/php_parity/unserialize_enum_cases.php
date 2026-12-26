<?php
set_error_handler(function (int $n, string $m): bool { echo $m, "\n"; return true; });
enum PT { case A; case B; const Q = 1; }
enum BK: string { case X = 'x'; case Y = 'y'; }
class K { public $e; public $f; }
foreach (['E:4:"PT:Z";', 'E:4:"NO:Z";', 'E:4:"PT:Q";', 'E:3:"K:A";', 'E:2:"PT";', 'E:4:"PT:A"', 'E:5:"PT:A";', 'E:0:"";', 'E:9:"PT:A";', 'a:1:{i:0;E:4:"PT:Z";}', 'E:4:"PT:B";', 'E:4:"pt:A";', 'E:4:"PT:a";', 'E', 'E:x', 'E:4:PT:A;'] as $s) {
    echo $s, "\n";
    var_dump(unserialize($s));
}
$x = unserialize('a:4:{i:0;E:4:"BK:Y";i:1;r:2;i:2;s:1:"k";i:3;R:4;}');
var_dump($x[0] === BK::Y, $x[1] === BK::Y, $x[2], $x[3]);
$k = new K; $k->e = PT::A; $k->f = BK::X; $l = unserialize(serialize([$k, $k->e, $k]));
var_dump($l[0]->e === PT::A, $l[0]->f === BK::X, $l[1] === PT::A, $l[2] === $l[0]);
try { unserialize('O:2:"PT":0:{}'); } catch (Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
