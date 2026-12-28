<?php
$b = $argc > 0 ? '#' : "\n";
foreach ([['?? ???#??? ??? ??#??? ?', 8], ['aaaa#bbbbbbbbbbbb cc', 6], ["x\nyyy yyy#z zz zzz", 5], ['a  b   c#', 3], ['##a#', 2], ['aaaa bbbb', 4], ['?????  ?????', 5]] as [$s, $w])
 foreach ([true, false] as $c) { echo json_encode(wordwrap($s, $w, $b, $c)), json_encode(wordwrap($s, $w, '<>', $c)), json_encode(wordwrap(strtr($s, ['#' => '<>']), $w, '<>', $c)), json_encode(wordwrap($s, $w, "\n", $c)), "\n"; }
echo wordwrap("The quick brown fox", 0, "|"), wordwrap("abc def", -1, "|"), wordwrap('', 5), "\n";
try { echo wordwrap("abc", 0, "|", true); } catch (ValueError $e) { echo $e->getMessage(), "\n"; }
try { echo wordwrap("abc", 2, "", true); } catch (ValueError $e) { echo $e->getMessage(), "\n"; }
