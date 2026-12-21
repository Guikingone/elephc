//! Purpose:
//! A closure calling a PRIVATE method of its lexical class on a subclass instance.
//!
//! Called from:
//! - The codegen integration harness on every executable supported target.
//!
//! Key details:
//! - Symfony's `QuestionHelper::ask()` runs `fn () => $this->doAsk(...)` on a
//!   `SymfonyQuestionHelper`; `doAsk()` is private, so it is not in the subclass table.

use crate::support::*;

/// `$this->p()` in a closure resolves the private method in the closure's lexical class.
#[test]
fn test_closure_calls_private_method_of_lexical_class_on_subclass_instance() {
    let out = compile_and_run(
        r#"<?php
class QH {
    public function a(): string { $i = function () { return $this->p("a"); }; return $i(); }
    public function b(): string { $i = fn () => $this->p("b"); return $this->run($i); }
    private function p(string $s): string { return "p$s"; }
    private function run(callable $c): string { return $c(); }
}
class S extends QH {}
$h = $argc > 5 ? new QH : new S;
echo $h->a(), "|", $h->b(), "\n";
"#,
    );
    assert_eq!(out, "pa|pb\n");
}

/// A scalar argument reaches a `string` parameter through a receiver whose candidates share no
/// signature (Symfony's `$node->childNodes->item(0)->setAttribute('priority', 5)`): it was bound
/// as the attribute NAME, and a `?int` crashed the program.
#[test]
fn test_scalar_argument_to_string_parameter_through_unknown_receiver() {
    let out = compile_and_run(
        r#"<?php
class A { public function m(string $a, string $b): string { return "$a=$b"; } }
class B { public function m(string $a, string $b, int $c = 0): string { return "B$a=$b"; } }
function p(): int { return 3; }
function q(): ?int { return 4; }
$o = $argc > 5 ? new B : new A;
$n = $argc > 5 ? null : $o;
echo $o->m('a', 5), "|", $o->m('b', 1.5), "|", $o->m('c', p()), "|", $o->m('d', true), "|", $o->m('e', q()), "\n";
echo $n->m('a', 5), "|", $n->m('b', 1.5), "|", $n->m('c', p()), "|", $n->m('d', true), "|", $n->m('e', q()), "\n";
"#,
    );
    assert_eq!(out, "a=5|b=1.5|c=3|d=1|e=4\na=5|b=1.5|c=3|d=1|e=4\n");
}
