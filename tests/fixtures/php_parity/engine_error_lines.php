<?php
enum F: string { case A = 'a'; }
enum G: int { case A = 1; }
class S { public int $i = 1; public ?S $n = null; }
function id($v) { return $v; }
function show(string $n, callable $c) {
    try { $c(); echo "$n none\n"; } catch (Throwable $e) {
        echo $n, ' ', get_class($e), ' "', $e->getMessage(), '" ', $e->getFile() === __FILE__ ? 'here' : 'elsewhere', ' ', $e->getLine();
        echo "\n";
    }
}
show('from', function () { $v = id('txt'); 
    return F::from($v); });
show('fromint', function () { $v = id('txt');
    return G::from($v); });
show('fromint2', function () { $v = id(7);
    return G::from($v); });
show('intdiv', function () { $v = id(-1);
    return intdiv(PHP_INT_MIN, $v); });
show('intdiv0', function () { $v = id(0);
    return intdiv(1, $v); });
show('mod', function () { $v = id(0);
    return 1 % $v; });
show('div', function () { $v = id(0);
    return 1 / $v; });
show('shift', function () { $v = id(-1);
    return 1 << $v; });
show('constant', function () { $v = id('NOPE');
    return constant($v); });
show('append', function () { $a = [PHP_INT_MAX => 1]; $a[id(1)] = 1;
    $a[] = 2; });
show('chunk', function () { $v = id(0);
    return array_chunk([1], $v); });
show('range', function () { $v = id(0);
    return range(1, 2, $v); });
show('combine', function () { $v = id([1]);
    return array_combine($v, [1, 2]); });
show('repeat', function () { $v = id(-1);
    return str_repeat('a', $v); });
show('prop', function () { $s = new S; $v = id('zz');
    $s->i = $v; });
show('nullm', function () { $s = id(null);
    return $s->foo(); });
show('undef', function () { $s = id('nofn');
    return $s(); });
show('newc', function () { $s = id('NoClass');
    return new $s; });
show('match', function () { $s = id(3);
    return match ($s) { 1 => 2 }; });
show('unpack', function () { $s = id(3);
    return [...$s]; });
show('strof', function () { $s = id('abc');
    $s[] = 'd'; });
show('conv', function () { $s = id(new S);
    return "a$s"; });
show('arith', function () { $s = id([]);
    return $s + 1; });
