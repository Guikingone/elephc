<?php
ob_start();
set_error_handler(function ($n, $m, $f, $l) { echo "H[$n] $m @$l\n"; return $l !== 9 && $l < 12; });
file_get_contents('/no/<b>"x"&\'y\'');
$a = []; echo $a['<i>"q"'];
trigger_error('user <u>"z"&');
unserialize('x"<');
echo intdiv(1, 1), "\n";
file_get_contents('/no/<b>"x"&\'y\'');
print_r(error_get_last());

fopen('/no/"q"<', 'r');
print_r(error_get_last());
echo $a['<i>"q"'];
trigger_error('user <u>"z"&');
array_combine([1], [2]);
json_encode("\xff");
