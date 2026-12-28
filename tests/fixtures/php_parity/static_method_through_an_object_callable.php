<?php
class N { static function make() { return 'made'; } function own() { return 'own'; } }
$o = new N; $a = new class { static function make() { return 'amade'; } function own() { return 'own'; } };
function call(mixed $c) { return is_callable($c) ? call_user_func($c) : 'not callable'; }
function ic(mixed $c) { return is_callable($c); }
function cu(mixed $c) { try { return call_user_func($c); } catch (Throwable $e) { return $e->getMessage(); } }
foreach ([[$o,'make'],[$a,'make'],[$a,'own']] as $p) { var_dump(ic($p), cu($p), call($p)); }
