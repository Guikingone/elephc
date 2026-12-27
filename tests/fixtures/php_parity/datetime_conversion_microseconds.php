<?php
$im = new DateTimeImmutable('2026-01-02 03:04:05.678901 Europe/Paris');
$mu = DateTime::createFromImmutable($im);
var_dump($mu == $im, $im <=> $mu, $mu->format('Y-m-d H:i:s.u e'));
$back = DateTimeImmutable::createFromMutable($mu);
var_dump($back == $im, $back->format('Y-m-d H:i:s.u e'));
foreach ([DateTimeImmutable::createFromInterface($mu), DateTime::createFromInterface($im)] as $d) var_dump($d == $im, $d->format('u'));
class Moment extends DateTimeImmutable {}
$m = Moment::createFromInterface($mu); echo get_class($m), $m->format(' H:i:s.u'), "\n";
