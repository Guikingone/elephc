<?php
function sh(Throwable $e) { var_dump(get_class($e), $e->getCode(), $e->getMessage(), $e->errorInfo ?? null, $e->getPrevious() === null); }
try { new PDO('sqlite:/nonexistent/dir/x.db'); } catch (PDOException $e) { sh($e); }
try { new PDO('nodriver:foo'); } catch (PDOException $e) { sh($e); }
$p = new PDO('sqlite::memory:');
try { $p->query('selec 1'); } catch (Exception $e) { sh($e); }
try { $p->commit(); } catch (PDOException $e) { sh($e); }
try { $s = $p->prepare('select ?'); $s->bindValue(5, 1); $s->execute(); } catch (PDOException $e) { sh($e); }
$p->exec('create table u (a int unique)'); $p->exec('insert into u values (1)');
try { $p->exec('insert into u values (1)'); } catch (RuntimeException $e) { sh($e); }
class My extends PDOException { function __construct(string $m, private string $st, ?Throwable $p = null) { parent::__construct($m, 7, $p); $this->code = $st; } }
$x = new My('mm', '42S02', $e); var_dump($x->getCode(), $x->getPrevious() === $e);
$y = new PDOException('m', 5, $e); var_dump($y->getCode(), $y->getPrevious() === $e, $y->errorInfo);
$r = new ReflectionClass('PDOException'); foreach ($r->getProperties() as $q) echo $q->class, '::', $q->name, ' '; echo "\n";
foreach ($r->getMethods() as $q) echo $q->class, '::', $q->name, ' '; echo "\n";
print_r(array_keys(get_class_vars('PDOException')));
