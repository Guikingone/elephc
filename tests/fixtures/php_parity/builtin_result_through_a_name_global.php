<?php
$f = "get_loaded_extensions"; var_dump(is_array($f())); $f = "get_defined_vars"; $f="get_included_files"; var_dump(count($f()));
$k = $argc ? 'loaded' : 'x'; $f = "get_{$k}_extensions"; var_dump(is_array($f())); $k = $argc ? 'array_' : 'x'; $f = "{$k}sum"; var_dump($f([1,2]));
