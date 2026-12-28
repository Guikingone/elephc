<?php
class FatalError extends \Error { public function __construct(string $m, private array $error = []) { parent::__construct($m); } public function getError(): array { return $this->error; } }
class SubE extends \Error {}
function a(\Throwable $e) { if (!$e instanceof FatalError) { $t = 1; } else { $t = $e->getError()['type']; } return $e instanceof FatalError ? "F$t" : "n$t"; }
function b(\Throwable $e) { if ($e instanceof FatalError) { $t = 'F'; } elseif ($e instanceof \Error) { $t = 'E'; } elseif ($e instanceof \ErrorException) { $t = 'X'; } else { $t = 'o'; } return $t; }
function c(\Throwable $e) { $m = $e->getMessage(); if ($e instanceof FatalError) { $m = 'F'.$m; } elseif ($e instanceof \Error) { $m = 'E'.$m; } return $m; }
function d(\Throwable $e) { if (str_contains($m = $e->getMessage(), "@")) { $m = 'q'; } if ($e instanceof FatalError) { $m = 'F'.$m; } elseif ($e instanceof \Error) { $m = 'E'.$m; } return $m; }
function g(\Throwable $e) { $h = null; if ($e instanceof FatalError) { $m = 'F'; } else { $m = 'E'; } try { echo $m; } catch (\Throwable $h) { } $e = i($e); return get_class($e); }
function i(\Throwable $e): \Throwable { return $e; }
foreach ([new Error('a'), new Exception('b'), new FatalError('c', ['type' => 1]), new SubE('s')] as $e) echo a($e), ' ', b($e), ' ', c($e), ' ', d($e), ' ', g($e), "\n";
