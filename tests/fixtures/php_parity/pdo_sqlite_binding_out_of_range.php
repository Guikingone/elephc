<?php
function r(callable $f) { try { var_dump($f()); } catch (Throwable $e) { echo get_class($e), '|', $e->getCode(), '|', $e->getMessage(), '|', json_encode($e->errorInfo ?? null), "\n"; } }
$p = new PDO('sqlite::memory:');
r(function () use ($p) { $s = $p->prepare('select ?'); $s->bindValue(5, 1); return $s->execute(); });
r(function () use ($p) { $s = $p->prepare('select ?'); $s->bindValue(5, null); return $s->execute(); });
r(function () use ($p) { $s = $p->prepare('select ?'); $s->bindValue(5, 'x', PDO::PARAM_LOB); return $s->execute(); });
r(function () use ($p) { $s = $p->prepare('select :a'); $s->bindValue(':b', 1); return $s->execute(); });
r(function () use ($p) { return $p->prepare('select :a')->execute(['b' => 1]); });
r(function () use ($p) { return $p->prepare('select ?')->execute([1, 2]); });
r(function () use ($p) { $s = $p->prepare('select ?'); $s->execute(); return $s->fetchAll(PDO::FETCH_NUM); });
r(function () use ($p) { $s = $p->prepare('select ?'); $s->bindValue(0, 1); return $s->execute(); });
r(function () use ($p) { $s = $p->prepare('select ?'); $v = 3; $s->bindParam(2, $v, PDO::PARAM_INT); return $s->execute(); });
$p->setAttribute(PDO::ATTR_ERRMODE, PDO::ERRMODE_SILENT);
r(function () use ($p) { $s = $p->prepare('select ?'); $s->bindValue(5, 1); return [$s->execute(), $s->errorCode(), $s->errorInfo()]; });
r(function () use ($p) { $s = $p->prepare('select ?'); $x = $s->execute([1, 2]); return [$x, $s->errorInfo(), $s->execute([1]), $s->errorInfo()]; });
