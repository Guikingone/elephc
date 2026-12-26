<?php
function g(): void { try { require_once __DIR__ . '/thrower.php'; } catch (Exception $e) { foreach ($e->getTrace() as $frame) { echo implode(',', array_keys($frame)), "\n"; } } }
g();
