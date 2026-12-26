<?php
$d = new DateTimeImmutable('2026-01-02 03:04:05.5', new DateTimeZone('Europe/Paris'));
var_dump($d); print_r((array)$d); echo json_encode((array)$d), "\n";
$r = new ReflectionObject($d); foreach ($r->getProperties() as $p) echo $p->getName(), "\n";
$r = new ReflectionClass(DateTime::class); echo count($r->getProperties()), "\n";
var_dump(get_object_vars($d)); var_dump(array_keys((array) new DateTimeZone('UTC')));
class Dd extends DateTime { public $x = 1; protected $y = 2; private $z = 3; }
$e = new Dd('2026-01-01 UTC'); print_r((array)$e); foreach ((new ReflectionClass($e))->getProperties() as $p) echo $p->class, '::', $p->name, "\n";
