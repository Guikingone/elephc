//! Purpose:
//! Emits the two routines behind the ORDER of `get_declared_classes()`,
//! `get_declared_interfaces()` and `get_declared_traits()`: `__rt_classlike_raise`, which marks a
//! class-like as declared, and `__rt_declared_names`, which lists the declared ones.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()`.
//! - `crate::codegen::lower_inst::classlike_activation` and
//!   `crate::codegen::source_units` raise through the first routine.
//! - `crate::codegen::lower_inst::builtins::types::lower_get_declared_names()` calls the second.
//!
//! Key details:
//! - An activation cell holds 0 while its class-like is not declared. A raised cell holds the
//!   state (1 declared, 2 bound early, 3 declared by the preload) in its low byte and the rank of
//!   its declaration above it, counted by `_classlike_declared_count`. Rank 0 is a cell the
//!   interpreter raised, which has no rank.
//! - php lists a class where its file was compiled, so a rank is given once and kept when the
//!   state changes.

use crate::codegen_support::runtime::portable::{Asm, Cond};
use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

/// How far the declaration rank is shifted above the state in an activation cell.
pub(crate) const RANK_SHIFT: u32 = 8;
/// How many ranks were given to declarations so far.
pub(crate) const DECLARED_COUNT_SYMBOL: &str = "_classlike_declared_count";
/// Bytes per row of the table `__rt_declared_names` reads: name pointer, name length, cell or 0.
pub(crate) const DECLARED_NAME_ROW: usize = 24;

const TABLE: usize = 8;
const REMAINING: usize = 16;
const NAMES: usize = 24;
const RANKED: usize = 32;
const RANK: usize = 40;
const COUNT: usize = 48;
const FRAME: usize = 64;

/// Emits `__rt_classlike_raise`: gives a clear activation cell the state 1 and the next rank, and
/// leaves a raised one alone.
///
/// The cell's address comes in `abi::temp_int_reg`. Every register but the platform's call
/// scratch (`x16`, `x17` / `r11`) keeps its value, so a raise site needs no spill.
pub(crate) fn emit_classlike_raise(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: classlike_raise ---");
    emitter.label_global("__rt_classlike_raise");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("ldr x16, [x10]");                              // the cell's current state
            emitter.instruction("cbnz x16, L_rt_classlike_raise_done");         // already declared: its rank stays
            abi::emit_symbol_address(emitter, "x16", DECLARED_COUNT_SYMBOL);
            emitter.instruction("ldr x17, [x16]");                              // ranks given so far
            emitter.instruction("add x17, x17, #1");                            // this declaration takes the next one
            emitter.instruction("str x17, [x16]");                              // publish the new count
            emitter.instruction(&format!("lsl x17, x17, #{RANK_SHIFT}"));       // the rank sits above the state
            emitter.instruction("orr x17, x17, #1");                            // state 1: declared
            emitter.instruction("str x17, [x10]");                              // raise the cell
            emitter.label("L_rt_classlike_raise_done");
            emitter.instruction("ret");                                         // back to the raise site
        }
        Arch::X86_64 => {
            emitter.instruction("cmp QWORD PTR [r10], 0");                      // is the cell still clear?
            emitter.instruction("jne L_rt_classlike_raise_done");               // already declared: its rank stays
            emitter.instruction("push rax");                                    // keep the caller's value
            abi::emit_symbol_address(emitter, "r11", DECLARED_COUNT_SYMBOL);
            emitter.instruction("mov rax, QWORD PTR [r11]");                    // ranks given so far
            emitter.instruction("add rax, 1");                                  // this declaration takes the next one
            emitter.instruction("mov QWORD PTR [r11], rax");                    // publish the new count
            emitter.instruction(&format!("shl rax, {RANK_SHIFT}"));             // the rank sits above the state
            emitter.instruction("or rax, 1");                                   // state 1: declared
            emitter.instruction("mov QWORD PTR [r10], rax");                    // raise the cell
            emitter.instruction("pop rax");                                     // give the caller's value back
            emitter.label("L_rt_classlike_raise_done");
            emitter.instruction("ret");                                         // back to the raise site
        }
    }
}

/// Emits `__rt_declared_names(table, count)`: a new list of the names whose row has no cell, or
/// an unranked raised one, in table order, then of the ranked ones in rank order.
///
/// The ranked rows are placed in a scratch array indexed by rank, so listing stays linear.
pub(crate) fn emit_declared_names(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: declared_names ---");
    emitter.label_global("__rt_declared_names");
    abi::emit_frame_prologue(emitter, FRAME);
    let mut a = Asm::new(emitter, "__rt_declared_names");
    let [t0, t1, t2, t3, ..] = a.t;
    let (table, count) = (a.arg(0), a.arg(1));
    a.store(table, TABLE);
    a.store(count, REMAINING);
    a.mov(a.arg(0), count);
    a.addi(a.arg(0), 1);
    a.li(a.arg(1), 16);
    a.call("__rt_array_new");
    a.store(a.ret, NAMES);
    a.note("one clear word per rank, rank 0 included");
    abi::emit_load_symbol_to_reg(a.e, t0, DECLARED_COUNT_SYMBOL, 0);
    a.store(t0, COUNT);
    a.addi(t0, 1);
    a.shl(t0, 3);
    a.mov(a.ret, t0);
    a.call("__rt_heap_alloc");
    a.store(a.ret, RANKED);
    a.load(t0, COUNT);
    a.load(t1, RANKED);
    a.li(t2, 0);
    a.label("clear");
    a.store_word(t2, t1, 0);
    a.addi(t1, 8);
    a.subi(t0, 1);
    a.bri(Cond::Ge, t0, 0, "clear");

    a.note("append the unranked names, place the ranked rows");
    a.label("row");
    a.load(t0, REMAINING);
    a.bri(Cond::Eq, t0, 0, "ranked");
    a.subi(t0, 1);
    a.store(t0, REMAINING);
    a.load(t1, TABLE);
    a.mov(t2, t1);
    a.addi(t2, DECLARED_NAME_ROW as u32);
    a.store(t2, TABLE);
    a.load_word(t2, t1, 16);
    a.bri(Cond::Eq, t2, 0, "append");
    a.load_word(t2, t2, 0);
    a.bri(Cond::Eq, t2, 0, "row");
    a.shr(t2, RANK_SHIFT);
    a.bri(Cond::Eq, t2, 0, "append");
    a.shl(t2, 3);
    a.load(t3, RANKED);
    a.add(t3, t2);
    a.store_word(t1, t3, 0);
    a.jmp("row");
    a.label("append");
    append_name(&mut a, t1);
    a.jmp("row");

    a.note("append the ranked names in order");
    a.label("ranked");
    a.li(t0, 0);
    a.store(t0, RANK);
    a.label("next");
    a.load(t0, RANK);
    a.load(t1, COUNT);
    a.br(Cond::Eq, t0, t1, "done");
    a.addi(t0, 1);
    a.store(t0, RANK);
    a.shl(t0, 3);
    a.load(t1, RANKED);
    a.add(t1, t0);
    a.load_word(t1, t1, 0);
    a.bri(Cond::Eq, t1, 0, "next");
    append_name(&mut a, t1);
    a.jmp("next");

    a.label("done");
    a.load(a.ret, RANKED);
    a.call("__rt_heap_free");
    a.load(a.ret, NAMES);
    abi::emit_frame_restore(a.e, FRAME);
    abi::emit_return(a.e);
}

/// Appends the name of the table row `row` points at to the result list.
fn append_name(a: &mut Asm<'_>, row: &str) {
    let scratch = a.t[2];
    a.mov(scratch, row);
    a.load_word(a.arg(1), scratch, 0);
    a.load_word(a.arg(2), scratch, 8);
    a.load(a.arg(0), NAMES);
    a.call("__rt_array_push_str");
    a.store(a.ret, NAMES);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// Verifies both routines are emitted on every target and share the rank counter.
    #[test]
    fn declaration_rank_routines_are_emitted_on_all_targets() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).expect("supported target"));
            emit_classlike_raise(&mut emitter);
            emit_declared_names(&mut emitter);
            let asm = emitter.output();
            assert!(asm.contains("__rt_classlike_raise:"), "{name}");
            assert!(asm.contains("__rt_declared_names:"), "{name}");
            assert!(asm.matches(DECLARED_COUNT_SYMBOL).count() >= 2, "{name}");
        }
    }
}
