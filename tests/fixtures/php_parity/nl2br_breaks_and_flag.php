<?php
function n($v) { return $v; } n('s'); n(1);
$s = "a\r\nb\n\rc\nd\re\n\nf\r";
foreach ([true, false, n(0), n('1')] as $f) echo json_encode(nl2br($s, $f)), "\n";
echo json_encode([nl2br($s), nl2br(use_xhtml: false, string: $s), nl2br(...[$s, false]), nl2br(...[$s])]), "\n";
echo json_encode([call_user_func('nl2br', $s, false), call_user_func_array('nl2br', [$s]), array_map('nl2br', ["x\ny"])]), "\n";
$f = 'nl2br'; echo json_encode($f("p\n", false)), json_encode((nl2br(...))("p\n", false)), "\n";
