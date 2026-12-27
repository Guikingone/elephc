<?php
class A { public int $id = 1; public array $l = []; public ?A $o = null; public $u; }
$a = new A; $n = $argc ? 'l' : 'id'; $r = &$a->$n; try { $r = 3; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } unset($r);
$r = &$a->l; try { $r = 3; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } unset($r);
$n = $argc ? 'o' : 'id'; $r = &$a->$n; try { $r = 3; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } unset($r);
foreach (['id', 'l', 'o', 'u'] as $k) { $r = &$a->$k; try { $r = 3; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } unset($r); }
