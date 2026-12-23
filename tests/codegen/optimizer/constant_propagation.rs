//! Purpose:
//! Groups the optimizer constant propagation integration test submodules into the parent suite.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Submodules group focused fixtures for straight-line programs, branching control paths, collections, loops.

use super::*;

// Tests for constant folding of expressions where all operands are known at compile time,
// e.g. `$x = 2; $y = 3; echo $x ** $y;` folding to a constant `8`.
#[path = "constant_propagation/straight_line.rs"]
mod straight_line;
// Tests for constant propagation through branching control structures that can merge
// identical constant assignments from different paths (if/else, ternary, match, switch, try/catch).
#[path = "constant_propagation/control_paths.rs"]
mod control_paths;
// Tests for constant propagation tracking scalar values through collection literals
// and list unpacking where all elements are compile-time constants.
#[path = "constant_propagation/collections.rs"]
mod collections;
// Tests for constant propagation through loop constructs where a variable written
// inside a loop can be treated as constant after the loop if all paths through the
// loop converge on the same constant value.
#[path = "constant_propagation/loops.rs"]
mod loops;

/// Verifies a `break` or `continue` under a `try`, `finally`, `switch` or inner loop keeps the
/// value it carries out of `do..while(false)`, `while(true)` and `for(;;)`: the assignment on the
/// fall-through path must not be propagated past the loop, with `--ir-opt` on or off.
#[test]
fn test_nested_loop_exit_is_not_overwritten_by_the_fallthrough_assignment() {
    let source = r#"<?php
function boom(int $n) { if ($n > 0) { throw new Exception(); } }
function a(int $n) { $t = 'none'; do { try { boom($n); } catch (Exception $e) { $t = 'caught'; break; } $t = 'fell'; } while (false); return $t; }
function b(int $n) { $t = 'none'; while (true) { try { boom($n); } catch (Exception $e) { $t = 'caught'; break; } $t = 'fell'; break; } return $t; }
function c(int $n) { $t = 'none'; for (;;) { try { boom($n); } catch (Exception $e) { $t = 'caught'; break; } $t = 'fell'; break; } return $t; }
function d(int $n) { $t = 'none'; do { try { try { boom($n); } finally { echo "in "; } } catch (Exception $e) { $t = 'outer'; break; } $t = 'fell'; } while (false); return $t; }
function e(int $n) { $t = "none"; do { try { boom($n); } catch (Exception $x) { $t = "caught"; break; } finally { echo "fin "; } $t = "fell"; } while (false); return $t; }
function f(int $n) { $t = 'none'; do { try { boom($n); } catch (Exception $e) { $t = 'continued'; continue; } $t = 'fell'; } while (false); return $t; }
function g(int $n) { $t = 'none'; while (true) { switch ($n) { case 0: break; default: $t = 'switch'; break 2; } $t = 'fell'; break; } return $t; }
function h(int $n) { $t = 'none'; do { foreach ([1] as $_) { if ($n > 0) { $t = 'inner'; continue 2; } } $t = 'fell'; } while (false); return $t; }
function i(int $n) { $t = 'none'; do { try { boom($n); $t = 'ran'; } catch (Exception $e) { if ($n > 0) { $t = 'nested if'; break; } } $t = 'fell'; } while (false); return $t; }

echo 'a=', a($argc), ';', a($argc - 1), "
";
echo 'b=', b($argc), ';', b($argc - 1), "
";
echo 'c=', c($argc), ';', c($argc - 1), "
";
echo 'd=', d($argc), ';', d($argc - 1), "
";
echo 'e=', e($argc), ';', e($argc - 1), "
";
echo 'f=', f($argc), ';', f($argc - 1), "
";
echo 'g=', g($argc), ';', g($argc - 1), "
";
echo 'h=', h($argc), ';', h($argc - 1), "
";
echo 'i=', i($argc), ';', i($argc - 1), "
";
$t = 'none'; do { try { boom($argc); } catch (Exception $e) { $t = 'caught'; break; } $t = 'fell'; break; } while (false); echo $t, "\n";
function retry(int $n) { $status = 'none'; while (true) { try { boom($n); } catch (Exception $e) { $status = 'failed'; break; } $status = 'ok'; break; } return $status; }
echo retry($argc), ' ', retry(0), "\n";
function sw(int $n) { $r = 'none'; while (true) { switch ($n) { case 1: $r = 'one'; break 2; } $r = 'other'; break; } return $r; }
echo sw($argc), ' ', sw(5), "\n";
function inner(int $n) { $r = 'a'; for (;;) { foreach ([1, 2] as $v) { if ($v === $n) { $r = 'hit'; break 2; } } $r = 'miss'; break; } return $r; }
echo inner($argc), ' ', inner(9), "\n";
function j(int $n) { $r = 'none'; while (true) { while (true) { if ($n > 0) { $r = 'two'; break 2; } break; } $r = 'out'; break; } return $r; }
function k(int $n) { $r = 'none'; do { do { switch ($n) { case 0: break; default: $r = 'cont'; continue 3; } } while (false); $r = 'out'; } while (false); return $r; }
function l(int $n) { $r = 'none'; while (true) { try { boom($n); } catch (Exception $e) { } finally { $r = 'finally'; if ($n > 0) { echo ''; } } foreach ([1] as $_) { if ($n > 0) { break 2; } } $r = 'out'; break; } return $r; }
function m(int $n) { $r = 'kept'; do { foreach ([1] as $_) { if ($n > 0) { break 2; } } $r = 'changed'; } while (false); return $r; }
function o(int $n) { $r = [1]; while (true) { switch ($n) { case 1: $r = [1, 2]; break 2; } $r = []; break; } return count($r); }
echo 'j=', j($argc), ';', j($argc - 1), "\n";
echo 'k=', k($argc), ';', k($argc - 1), "\n";
echo 'l=', l($argc), ';', l($argc - 1), "\n";
echo 'm=', m($argc), ';', m($argc - 1), "\n";
echo 'o=', o($argc), ';', o($argc - 1), "\n";
"#;
    let expected = "a=caught;fell\nb=caught;fell\nc=caught;fell\nd=in outer;in fell\ne=fin caught;fin fell\nf=continued;fell\ng=switch;fell\nh=inner;fell\ni=nested if;fell\ncaught\nfailed ok\none other\nhit miss\nj=two;out\nk=cont;out\nl=finally;out\nm=kept;changed\no=2;0\n";
    assert_eq!(compile_and_run(source), expected);
    assert_eq!(without_ir_opt(|| compile_and_run(source)), expected);
}
