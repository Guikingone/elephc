<?php
function show(Exception $e): void { foreach ($e->getTrace() as $frame) { echo implode(',', array_keys($frame)), "\n"; } }
function direct(): void { try { require_once __DIR__ . '/thrower.php'; } catch (Exception $e) { show($e); } }
function nested(): void { try { require_once __DIR__ . '/nested_thrower.php'; } catch (Exception $e) { show($e); echo basename($e->getTrace()[1]['args'][0]), "\n"; } }
direct();
nested();
