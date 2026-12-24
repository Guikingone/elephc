<?php
class H { public $v; public ?array $a = null; public int $n = 0; }
function bi(int &$i, H $h) { $h->v = &$i; $i++; }
function probe(): void {
    $h = new H; $n = 4; bi($n, $h); $n += 10; echo $n, "\n";
    unset($h->v); $n = 1;
    var_dump(isset($h->v), empty($h->v), property_exists($h, 'v'), $n);
    $h->v = 7;
    var_dump($h->v, isset($h->v), $n);
}
probe();
