<?php
namespace N; class K {} 
$f = "get_declared_classes"; echo count($f()) > 3 ? "y" : "n", "\n";
$k = $argc ? 'classes' : 'x'; $f = "get_declared_$k"; echo in_array('N\K', $f(), true) ? "y" : "n", "\n";
echo count(\call_user_func($f)) > 3 ? "y":"n", "\n";
$g = get_declared_interfaces(...); echo in_array('Traversable', $g(), true) ? "y":"n", "\n";
$m = $argc ? 'class_exists' : 'x'; var_dump($m('N\K'), \function_exists($m), \function_exists($f), \is_callable($f));
foreach (['class','interface','trait'] as $k) { $q = "{$k}_exists"; var_dump($q('Countable')); }
