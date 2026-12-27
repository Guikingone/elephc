<?php
// A `foreach` by reference over a static local writes into the static, call after call.
function plain() {
    static $a = [1, 2, 3];
    foreach ($a as &$v) {
        $v++;
    }
    unset($v);
    echo implode(',', $a), "\n";
}
function grown() {
    static $a = [];
    $a[] = 1;
    foreach ($a as $k => &$v) {
        $v += 2;
    }
    unset($v);
    echo implode(',', $a), "\n";
}
function lazily() {
    static $a = null;
    $a ??= ['x' => 1, 'y' => 'z'];
    foreach ($a as $k => &$v) {
        $v .= $k;
    }
    unset($v);
    echo implode(',', $a), "\n";
}
function nested() {
    static $a = ['k' => [1, 2]];
    foreach ($a['k'] as &$v) {
        $v *= 2;
    }
    unset($v);
    echo implode(',', $a['k']), "\n";
}
function structured() {
    static $a = [['n' => 1], ['n' => 5]];
    foreach ($a as &$row) {
        $row['n']++;
    }
    unset($row);
    echo json_encode($a), "\n";
}
class Holder {
    public function run() {
        static $a = ['p', 'q'];
        foreach ($a as $i => &$v) {
            $v .= $i;
        }
        unset($v);
        echo implode(',', $a), "\n";
    }
}
for ($i = 0; $i < 3; $i++) {
    plain();
    grown();
    lazily();
    nested();
    structured();
    (new Holder)->run();
}
