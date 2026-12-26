<?php
class C { public array $data = ['forms' => [], 'h' => []];
  function &mk(array &$o, string $k): array { $out = &$o[$k]; $out = ['id' => $k]; $out['children'] = []; return $out; } 
  function go(): void { $this->data['forms']['c'] = &$this->mk($this->data['h'], 'c'); }
  function each(): void { foreach ($this->data['h'] as &$x) { if (isset($x['id'])) { $x['type'] = 1; } } } }
$c = new C; $c->go(); echo json_encode($c->data), "\n", serialize($c->data), "\n"; $c->each(); echo json_encode($c->data), "\n", serialize($c->data), "\n", serialize($c->data['forms']), "\n";
$a = ['f' => [], 'h' => ['k' => ['id' => 1]]]; $a['f']['k'] = &$a['h']['k']; echo serialize($a), "\n"; echo serialize($a['f']), "\n";
foreach ($a['h'] as &$y) { $y['t'] = 2; } unset($y); echo serialize($a), "\n", json_encode($a), "\n"; var_dump($a['f']);
foreach ($a as $k => $v) { echo $k, gettype($v), count($v), gettype($v['k']), "\n"; }
$b = ['p' => 1, 'q' => ['z' => 2]]; $r = &$b['q']; $s = &$b['p']; foreach ($b as $k => $v) { echo $k, gettype($v), "\n"; } echo serialize($b), "\n";
