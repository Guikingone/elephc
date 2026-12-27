<?php
#[AllowDynamicProperties] class E { public $a; }
function dq($o) { unset($o->a['a']); return $o; }
echo json_encode(dq(new E)), "\n";
