<?php
function p(mixed $c, $k) { echo isset($c[$k]) ? 'y' : 'n', empty($c[$k]) ? 'y' : 'n'; try { echo $c[$k] ?? 'd'; } catch (Throwable $e) { echo get_class($e); } echo "\n"; }
$l = new SplStack; $l->push(0); $l->push(5); p($l, 0); p($l, 1); p($l, 7);
$f = SplFixedArray::fromArray([0, 3]); p($f, 0); p($f, 1); p($f, 9);
$q = new SplObjectStorage; $o = new stdClass; $q[$o] = 'v'; p($q, $o); p($q, new stdClass);
$w = new WeakMap; $w[$o] = 'w'; p($w, $o); p($w, new stdClass);
p(['a' => 0, 'b' => 2], 'a'); p(['b' => 2], 'b'); p(['b' => 2], 'zz'); p('str', 1); p('str', 9); p(null, 1); p(5, 1);
