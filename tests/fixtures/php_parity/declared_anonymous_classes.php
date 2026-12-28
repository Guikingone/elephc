<?php
interface I {} class Z implements I {}
function anon($x) { return $x ? new class extends Z { const A = 1; } : new class { const B = 2; }; }
function user() { foreach (get_declared_classes() as $c) { $r = new ReflectionClass($c); if (!$r->isInternal()) echo str_replace("\0", '@', preg_replace('~\0.*~', "\0", $c)), $r->isAnonymous() ? ' anon' : '', "\n"; } echo "--\n"; }
user(); $o = anon($argc > 0); user(); $p = anon($argc < 0); user(); var_dump(get_class($o) === array_values(array_filter(get_declared_classes(), fn($c) => str_contains($c, 'Z@anonymous')))[0]);
