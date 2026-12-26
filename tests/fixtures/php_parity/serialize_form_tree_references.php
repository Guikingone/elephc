<?php
class F implements IteratorAggregate { public function __construct(public string $n, public array $c = []) {} public function getIterator(): Traversable { return new ArrayIterator($this->c); } public function has($n) { return isset($this->c[$n]); } public function get($n) { return $this->c[$n]; } }
class V { public array $children = []; public function __construct(public string $id) {} }
class C {
  private array $dataByForm = []; private array $dataByView = []; private array $formsByView = []; public array $data = ['forms' => [], 'forms_by_hash' => []];
  function assoc(F $f, V $v): void { $this->formsByView[spl_object_hash($v)] = spl_object_hash($f); }
  function conf(F $f): void { $h = spl_object_hash($f); if (!isset($this->dataByForm[$h])) $this->dataByForm[$h] = []; $this->dataByForm[$h] = array_replace($this->dataByForm[$h], ['id' => 'i' . $f->n, 'name' => $f->n]); foreach ($f as $c) $this->conf($c); }
  function view(V $v): void { $h = spl_object_hash($v); if (!isset($this->dataByView[$h])) $this->dataByView[$h] = []; $this->dataByView[$h] = array_replace($this->dataByView[$h], ['view_vars' => ['id' => $v->id]]); foreach ($v->children as $c) $this->view($c); }
  function pre(F $f): void { $this->data['forms'][$f->n] = &$this->rp($f, $this->data['forms_by_hash']); }
  function fin(F $f, V $v): void { $this->data['forms'][$f->n] = &$this->rf($f, $v, $this->data['forms_by_hash']); }
  private function &rp(F $form, array &$o): array { $h = spl_object_hash($form); $out = &$o[$h]; $out = $this->dataByForm[$h] ?? []; $out['children'] = []; foreach ($form as $n => $c) { $out['children'][$n] = &$this->rp($c, $o); } return $out; }
  private function &rf(?F $form, V $view, array &$o): array {
    $vh = spl_object_hash($view); $fh = null;
    if (null !== $form) { $fh = spl_object_hash($form); } elseif (isset($this->formsByView[$vh])) { $fh = $this->formsByView[$vh]; }
    if (null !== $fh) { $out = &$o[$fh]; }
    $out = $this->dataByView[$vh] ?? [];
    if (null !== $fh) { $out = array_replace($out, $this->dataByForm[$fh] ?? []); }
    $out['children'] = [];
    foreach ($view->children as $n => $cv) { $cf = $form?->has($n) ? $form->get($n) : null; $out['children'][$n] = &$this->rf($cf, $cv, $o); }
    return $out; }
}
$f = new F('comment', ['content' => new F('content')]); $v = new V('v'); $v->children = ['content' => new V('vc'), '_token' => new V('vt')]; $tf = new F('_token');
$c = new C; $c->conf($f); $c->pre($f); $c->assoc($f, $v); $c->assoc($tf, $v->children['_token']); $c->conf($tf); $c->view($v); $c->fin($f, $v);
echo json_encode($c->data['forms']), "\n", count($c->data['forms_by_hash']), "\n";
foreach ($c->data['forms_by_hash'] as &$x) { $x['type'] = 1; } unset($x); echo json_encode(array_values($c->data['forms_by_hash'])), "\n", serialize($c->data['forms']), "\n";
