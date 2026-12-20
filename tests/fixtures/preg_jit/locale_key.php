<?php
$before = preg_match('/^\w$/', "\xe9");
$loc = setlocale(LC_CTYPE, 'en_US.ISO8859-1', 'en_US.ISO-8859-1');
if ($loc === false) { echo "SKIP\n"; exit; }
var_dump($before, preg_match('/^\w$/', "\xe9"));
setlocale(LC_CTYPE, 'C');
var_dump(preg_match('/^\w$/', "\xe9"));
