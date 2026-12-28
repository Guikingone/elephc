<?php
$p = new PDO('sqlite::memory:'); $p->exec('create table a (id int)');
try { $p->exec('create table a (id int)'); } catch (PDOException $e) {
 var_dump($e->getCode()); foreach ((array) $e as $k => $v) { echo str_replace("\0", '~', $k), ' ', gettype($v), ' ', is_scalar($v) ? substr(basename((string) $v), 0, 60) : '', "\n"; }
 var_dump($e->errorInfo);
}
$x = new PDOException('m', 5); foreach ((array) $x as $k => $v) { echo str_replace("\0", '~', $k), ' ', gettype($v), "\n"; }
