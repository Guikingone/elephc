<?php
class FE extends \Error {
    public function __construct(string $m, \Throwable $p) {
        parent::__construct($m, $p->getCode(), $p->getPrevious());
        foreach (['file' => $p->getFile(), 'line' => $p->getLine(), 'trace' => $p->getTrace()] as $property => $value) {
            $refl = new \ReflectionProperty(\Error::class, $property);
            $refl->setValue($this, $value);
        }
    }
}
function boom() { $c = 'Nope'; return new $c(); }
try { boom(); } catch (\Throwable $e) {
    $f = new FE('Attempted', $e);
    var_dump($f->getLine(), $f->getMessage());
    var_dump((array) $f === [] , ((array) $f)["\0*\0line"]);
    foreach ([$f, $e] as $x) { $l = $x->getLine(); echo gettype($l), $l + 1, "\n"; $a = ['line' => $x->getLine()]; var_dump($a); }
}
