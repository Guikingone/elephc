<?php
class K { static $i = 3; }
try { var_dump(isset(K::$nope)); } catch (Error $e) { echo $e->getMessage(), "\n"; }
try { var_dump(isset(K::$nope['k'])); } catch (Error $e) { echo $e->getMessage(), "\n"; }
try { var_dump(isset(K::$nope->k)); } catch (Error $e) { echo $e->getMessage(), "\n"; }
try { var_dump(empty(K::$nope)); } catch (Error $e) { echo $e->getMessage(), "\n"; }
try { var_dump(empty(K::$nope['k'])); } catch (Error $e) { echo $e->getMessage(), "\n"; }
try { var_dump(K::$nope ?? 5); } catch (Error $e) { echo $e->getMessage(), "\n"; }
try { var_dump(K::$nope['k'] ?? 6); } catch (Error $e) { echo $e->getMessage(), "\n"; }
try { var_dump(K::$nope->k ?? 7); } catch (Error $e) { echo $e->getMessage(), "\n"; }
try { var_dump(K::$nope->k['z'] ?? 7); } catch (Error $e) { echo $e->getMessage(), "\n"; }
$n = 'nope';
var_dump(isset(K::$$n), K::$$n['k'] ?? 'default', empty(K::$$n), K::$$n ?? 5, empty(K::${'nope'}), empty(K::${'i'}));
