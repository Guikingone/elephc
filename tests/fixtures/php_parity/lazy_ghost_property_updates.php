<?php
class U { public $a = 1; public int $b = 2; public ?U $n = null; }
$rc = new ReflectionClass(U::class);
$t = function (string $l, callable $f) use ($rc) { $u = $rc->newLazyGhost(function (U $o) { echo "[I]"; $o->b = 7; }); $r = $f($u); echo $l, $r, "\n"; };
$t('incr', function ($u) { $u->b++; return $u->b; }); echo "z\n";
$t('ref', function ($u) { $x = &$u->a; $x = 9; return $u->a; });echo "z\n";
$t('incr', function ($u) { $u->b++; return $u->b; }); echo "z\n";
$t('cast', fn($u) => count((array) $u));
