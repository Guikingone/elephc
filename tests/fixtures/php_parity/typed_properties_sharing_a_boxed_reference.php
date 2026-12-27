<?php
// Typed properties that join a reference something else holds: a boxed parameter cell, a
// constructor's typed parameter, another object, and a variable bound again on each loop turn.
class Pair {
    public int $i = 4;
    public int $j = 1;
}
class Named {
    public string $name = '';
}
class Built {
    public int $i = 4;
    public int $j;
    public function __construct(int &$q) {
        $this->i = &$q;
        $this->j = &$q;
    }
}
class Untyped {
    public $i = 4;
    public $j;
    public function __construct(int &$q) {
        $this->i = &$q;
        $this->j = &$q;
    }
}
function throughParameter(&$r) {
    $a = new Pair;
    $b = new Pair;
    $a->i = &$r;
    $b->i = &$r;
    $b->i = 8;
    echo $a->i, "\n";
}
function appended(&$r) {
    $n = new Named;
    $n->name = &$r;
    $n->name .= 8;
    echo $n->name, "\n";
}
$z = 2;
throughParameter($z);
echo $z, "\n";
$text = "q$argc";
appended($text);
echo $text, "\n";
$z = 2;
$built = new Built($z);
$z = 5;
echo $built->i, $built->j;
$built->j = 9;
echo $built->i, $z, "\n";
$z = 2;
$untyped = new Untyped($z);
$z = 5;
echo $untyped->i, $untyped->j;
$untyped->j = 9;
echo $untyped->i, $z, "\n";
$all = [];
$shared = 7;
for ($k = 0; $k < 3; $k++) {
    $pair = new Pair;
    $pair->i = &$shared;
    $pair->j = &$shared;
    $pair->j = $k;
    $all[] = $pair;
}
echo $all[0]->i, $all[1]->j, $all[2]->i, $shared, "\n";
