<?php
class FatalError extends \Error { public function __construct(string $m, int $c, private array $error) { parent::__construct($m, $c); } public function getError(): array { return $this->error; } }
class H { public function h(\Throwable $x): void { $t = 1; if (!$x instanceof FatalError) { $t = 1; } else { $t = 2; }
 $m = $x->getMessage(); if ($x instanceof FatalError) { $m = 'Fatal '.$m; } elseif ($x instanceof \Error) { $m = 'Uncaught Error: '.$m; } else { $m = 'E'.$m; } echo $m, "\n"; $x = $this->e($x); echo get_class($x); } private function e(\Throwable $e): \Throwable { return $e; } }
(new H)->h(new Error('a')); (new H)->h(new Exception('a')); (new H)->h(new FatalError('a', 0, ['type' => 1]));
