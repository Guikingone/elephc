<?php
interface II {} trait TT {}
foreach (['class','interface','trait'] as $k) { $q = "{$k}_exists"; var_dump($q('Countable')); }
$k = $argc ? 'interface' : 'x'; $q = "{$k}_exists"; var_dump($q('Countable'));
