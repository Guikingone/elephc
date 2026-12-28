<?php
class P extends Exception { protected $code = 0; public ?array $i = null; }
class Q extends Exception { public ?array $i = null; }
foreach ([new P('a'), new Q('b')] as $e) { foreach ((array) $e as $k => $v) echo str_replace("\0", '~', $k), ' '; echo "\n"; }
