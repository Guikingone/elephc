<?php
echo memory_get_usage(true) % 2097152, ' ', memory_get_peak_usage(true) % 2097152, ' ', memory_get_usage(true) >= memory_get_usage() ? 'y' : 'n', "\n";
