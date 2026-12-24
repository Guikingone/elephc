<?php
$vals = [0.0, -0.0, 0.5, -0.5, 1.5, 2.5, -1.5, -2.5, 12.5, 1234.5, -1234.5, 1.005, -1.005, 2.675, -2.675, 1.955, 5.055, 5.5, -0.4, -0.04, -0.005, 0.045, 1234567.8945, 999.995, -999.9995, 1e15 + 0.5, 123456789012345.67, 1e22, 1.0e-7, 4503599627370495.5, INF, -INF, NAN];
foreach ($vals as $v) {
    $x = $argc > 0 ? $v : 1.0;
    echo var_export($x, true), ':';
    foreach ([-3, -1, 0, 1, 2, 3, 10] as $d) {
        echo ' ', number_format($x, $d), ' ', var_export(round($x, $d), true), ';';
    }
    echo ' ', number_format($x), ' ', var_export(round($x), true), ' ', number_format($x, 2, ',', ' '), "\n";
}
foreach ([0, 5, -5, 15, 25, -25, 1234567] as $n) { echo number_format($n), ' ', number_format($n, -1), ' ', number_format($n, 2), "\n"; }
echo strlen(number_format(1.5, 1100)), ' ', number_format(-1234.5, -5), "\n";
