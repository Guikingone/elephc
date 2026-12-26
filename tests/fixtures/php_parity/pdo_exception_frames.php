<?php
function show(Throwable $e) { echo $e->getLine(), ' ', $e->getMessage(), "\n"; foreach ($e->getTrace() as $f) echo '  ', $f['class'] ?? '', $f['type'] ?? '', $f['function'], ' ', $f['line'] ?? '-', "\n"; }
$db = new PDO('sqlite::memory:');
try { $db->query('select * from nope'); } catch (PDOException $e) { show($e); }
try { $db->exec('select * from nope'); } catch (PDOException $e) { show($e); }
try { $db->prepare('select * from nope'); } catch (PDOException $e) { show($e); }
$db->exec('create table t(a unique)'); $s = $db->prepare('insert into t values (?)'); $s->execute([1]);
try { $s->execute([1]); } catch (PDOException $e) { show($e); }
