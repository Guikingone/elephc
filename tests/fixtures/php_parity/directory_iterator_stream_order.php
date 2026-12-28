<?php
$d = sys_get_temp_dir() . '/elephc_order_' . getmypid(); mkdir($d);
foreach (['zeta', 'alpha', 'mid', 'Beta', '10', '9', 'q.txt', 'a.txt', 'omega', 'k'] as $n) { touch("$d/$n"); }
$read = []; $h = opendir($d); while (false !== $e = readdir($h)) { if ($e[0] !== '.') $read[] = $e; } closedir($h);
$plain = []; foreach (new DirectoryIterator($d) as $f) { if (!$f->isDot()) $plain[] = $f->getFilename(); }
$files = []; foreach (new FilesystemIterator($d) as $f) { $files[] = $f->getFilename(); }
$deep = []; foreach (new RecursiveIteratorIterator(new RecursiveDirectoryIterator($d, FilesystemIterator::SKIP_DOTS)) as $f) { $deep[] = $f->getFilename(); }
var_dump(count($read), $plain === $read, $files === $read, $deep === $read);
foreach ($read as $n) { unlink("$d/$n"); } rmdir($d);
