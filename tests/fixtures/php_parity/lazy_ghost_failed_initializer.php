<?php
class U { public $a = 1; public int $b = 2; function __destruct() { echo "D"; } }
class X extends Exception { function __destruct() { echo "X"; } }
function mk($f) { return (new ReflectionClass(U::class))->newLazyGhost($f); }
function a() { $g = mk(function () { throw new X('x'); }); try { $g->b; } catch (Exception $e) { echo $e->getMessage(); } $e = null; echo "a\n"; }
function b() { $g = mk(function () { throw new X('x'); }); try { $g->b = 3; } catch (Exception $e) { echo $e->getMessage(); } $e = null; echo "b\n"; }
function c() { $g = mk(function () { throw new X('x'); }); try { $h = clone $g; } catch (Exception $e) { echo $e->getMessage(); } $e = null; echo "c\n"; }
function d() { $g = mk(function () { throw new X('x'); }); try { json_encode($g); } catch (Exception $e) { echo $e->getMessage(); } $e = null; echo "d\n"; }
a(); b(); c(); d();
