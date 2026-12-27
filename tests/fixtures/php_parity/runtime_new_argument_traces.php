<?php
error_reporting(E_ALL & ~E_DEPRECATED);
class G { public $v; public function __construct(DateTime $d, int $x = 1) { $this->v = $x; } }
class H { public $v; public function __construct(array $d, ?string $x = null) { $this->v = [$d, $x]; } }
class I { public $v; public function __construct(string $d, int ...$x) { $this->v = [$d, $x]; } }
class J { public $v; public function __construct(callable $d, bool $x = false, float $y = 1.5) { $this->v = [$x, $y]; } }
class K { public $v; public function __construct(int|float $d, ?G $x = null) { $this->v = [$d, $x]; } }
class L extends I {}
function w(Throwable $e) { echo get_class($e), ' ', str_replace(__FILE__, 'F', $e->getMessage()), ' ', $e->getLine(), "\n"; foreach ($e->getTrace() as $t) echo '   ', str_replace(__FILE__, 'F', $t['file'] ?? '-'), ':', $t['line'] ?? '-', ' ', $t['class'] ?? '', $t['type'] ?? '', $t['function'], ' ', count($t['args'] ?? []), "\n"; }
function one(string $c, mixed $a) { try { $o = new $c($a); echo $c, ' ', json_encode($o), "\n"; } catch (Throwable $e) { w($e); } }
function two(string $c, mixed $a, mixed $b) { try { $o = new $c($a, $b); echo $c, ' ', json_encode($o), "\n"; } catch (Throwable $e) { w($e); } }
function nam(string $c, mixed $a, mixed $b) { try { $o = new $c(x: $b, d: $a); echo $c, ' ', json_encode($o), "\n"; } catch (Throwable $e) { w($e); } }
foreach (['G','H','I','J','K','L'] as $c) foreach ([null, 'zz', '12', 4.0, 4.5, [1], true, new stdClass, 'strlen', new DateTime('2020-01-01')] as $v) { one($c, $v); two($c, $v, $v); two($c, 'strlen', $v); if ($c !== 'I' && $c !== 'L') nam($c, $v, 1); }
