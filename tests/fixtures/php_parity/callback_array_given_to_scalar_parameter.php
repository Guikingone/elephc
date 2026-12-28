<?php
function said(TypeError $e) { echo preg_replace(['/closure:.*?:\d+(?=})/', '/, called in .* on line/'], ['closure', ', called on line'], $e->getMessage()), "\n"; }
$k = $argc;
try { call_user_func(fn(string $z) => $z, [$k]); } catch (TypeError $e) { said($e); }
function need(int $a) { return $a; }
try { call_user_func('need', [$k]); } catch (TypeError $e) { said($e); }
try { call_user_func_array('need', [[1]]); } catch (TypeError $e) { said($e); }
try { echo array_sum(array_map(fn(int $z) => $z, [[1]])); } catch (TypeError $e) { said($e); }
