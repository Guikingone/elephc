<?php
class Stamp extends DateTimeImmutable { public int $extra = 1; }
class Post { public ?DateTimeImmutable $at = null; }
function read(object $o, string $k): mixed { return $o->$k; }
function all(mixed $x, mixed $y): string {
    return (int) ($x == $y) . (int) ($x != $y) . (int) ($x < $y) . (int) ($x >= $y) . ($x <=> $y);
}
$dates = [
    new DateTimeImmutable('2026-12-27 11:36:05.123456 UTC'), new DateTimeImmutable('2026-12-27 11:36:00 UTC'),
    new DateTime('2026-12-27 12:36:00 Europe/Paris'), new Stamp('2026-12-27 11:36:05.123457 UTC'), new Stamp('2026-12-27 11:36:00 UTC'),
];
foreach ($dates as $x) {
    foreach ($dates as $y) echo all($x, $y), ' ';
    echo "\n";
}
$post = new Post; $post->at = $dates[0];
$getValue = fn() => read($post, 'at');
$value = $argc > 5 ? 'none' : $dates[1];
var_dump($value instanceof DateTimeInterface && $value == $getValue());
$post->at = new DateTimeImmutable('@1798371360');
var_dump($value instanceof DateTimeInterface && $value == $getValue());
var_dump(in_array($dates[2], [$dates[0], $dates[1]]), in_array($dates[3], [$dates[0], $dates[1]]));
var_dump([$dates[1]] == [$dates[2]], ['a' => $dates[0]] == ['a' => $dates[3]], array_search($dates[4], $dates));
var_dump(all($dates[0], null), all($dates[0], new stdClass), all(new DateTimeZone('UTC'), new DateTimeZone('UTC')));
$x = $dates[0]; $c = clone $x; var_dump(all($x, $c), all($x, $x), match (true) { $x == $dates[3] => 'same', default => 'other' });
