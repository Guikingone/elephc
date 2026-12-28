<?php
function n1(?int $q) { var_dump($q); }
class K { function s(?int $q) { var_dump($q); } }
$v = $argc > 5 ? null : '12'; n1($v); (new K)->s($v); $f = n1(...); $f($v);
$bad = $argc > 5 ? null : 'abc';
try { n1($bad); } catch (TypeError $e) { echo preg_replace('/, called.*/', '', $e->getMessage()), "\n"; }
