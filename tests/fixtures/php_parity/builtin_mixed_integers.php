<?php
function n($v) { return $v; } n('s'); n([1]);
var_dump(call_user_func('pow',2,3), array_map('pow',[2],[3])); $f='pow'; var_dump($f(2,-1), pow(...[2,5]), pow(num: 2, exponent: 3));
try { pow(n([]), 2); } catch (TypeError $e) { echo $e->getMessage(), $e->getLine(), "\n"; }
[$a,$b] = array_pad(explode(':', 'x:y'), 3, null); echo $a, $b, "\n";
foreach (array_pad(['k'=>1], 3, 'q') as $k => $v) echo $k, $v, ' ';
foreach (array_chunk(['a','b','c'], n(2)) as $c) echo implode('-', $c), count($c), ' ';
foreach (array_chunk(['a','b','c'], n(2), true) as $i => $c) foreach ($c as $k => $v) echo $i, $k, $v, ' ';
foreach (array_chunk(['a','b','c'], 2, n(false)) as $i => $c) foreach ($c as $k => $v) echo $i, $k, $v, ' ';
foreach (array_reverse(['a','b'], n(true)) as $k => $v) echo $k, $v, ' ';
foreach ([0, -1] as $x) try { array_chunk(['a'], n($x)); } catch (ValueError $e) { echo $e->getMessage(), $e->getLine(), "\n"; }
print_r(pathinfo('/a/b.c', n(15))); echo pathinfo('/a/b.c', n(2)), "\n";
print_r(array_filter(['a'=>1,'b'=>2], fn($k) => $k === 'a', n(2)));
