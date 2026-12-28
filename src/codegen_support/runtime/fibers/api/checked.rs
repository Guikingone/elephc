//! Purpose:
//! Emits the PHP-facing entries of `Fiber::start()`, `resume()`, `throw()` and `suspend()`, which
//! refuse a switch while a signal handler runs and otherwise continue in the shared helper.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters` through `crate::codegen_support::runtime::fibers`.
//! - Compiled Fiber method calls and the interpreter bridge call the emitted `*_checked` symbols.
//!
//! Key details:
//! - Generators and forced unwinds enter the unchecked helpers: php blocks Fiber switches inside a
//!   signal handler, never generators, although both run on the same coroutine stacks here.
//! - The check runs before any coroutine state changes, so a refused Fiber stays usable.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::codegen_support::runtime::portable::{Asm, Cond};

use super::super::force_close::FORCE_CLOSE_OFFSET;
use super::common;

/// The `Fiber` methods that switch stacks.
#[derive(Clone, Copy, PartialEq)]
enum Entry {
    Start,
    Resume,
    Throw,
    Suspend,
}

impl Entry {
    /// The method's name inside the runtime symbols.
    fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Resume => "resume",
            Self::Throw => "throw",
            Self::Suspend => "suspend",
        }
    }

    /// The argument holding a transferred `Mixed` owner that a refusal must release.
    fn owned_argument(self) -> Option<usize> {
        match self {
            Self::Resume => Some(1),
            Self::Suspend => Some(0),
            Self::Start | Self::Throw => None,
        }
    }
}

/// Emits the four `__rt_fiber_<method>_checked` entries.
pub fn emit_fiber_checked_entries(emitter: &mut Emitter) {
    for entry in [Entry::Start, Entry::Resume, Entry::Throw, Entry::Suspend] {
        emit_entry(emitter, entry);
    }
}

/// Emits one entry. It takes the arguments of `__rt_fiber_<method>` and jumps there with them
/// untouched unless a signal handler is running, in which case it raises php's `FiberError`.
fn emit_entry(emitter: &mut Emitter, entry: Entry) {
    let helper = format!("__rt_fiber_{}", entry.name());
    let symbol = format!("{helper}_checked");
    let (flag, coroutine) = match emitter.target.arch {
        Arch::AArch64 => ("x10", "x12"),
        Arch::X86_64 => ("r10", "r8"),
    };
    emitter.blank();
    emitter.comment(&format!("--- runtime: fiber_{}_checked ---", entry.name()));
    emitter.label_global(&symbol);
    abi::emit_load_symbol_to_reg(emitter, flag, "__rt_pcntl_dispatching", 0);
    let mut asm = Asm::new(emitter, &symbol);
    asm.bri(Cond::Eq, flag, 0, "allowed");
    if entry == Entry::Suspend {
        // php reports a suspension outside a Fiber, or in one being destroyed, first.
        abi::emit_load_symbol_to_reg(asm.e, coroutine, "_fiber_current", 0);
        asm.bri(Cond::Eq, coroutine, 0, "allowed");
        asm.load_word(flag, coroutine, FORCE_CLOSE_OFFSET as usize);
        asm.bri(Cond::Ne, flag, 0, "allowed");
    }
    abi::emit_frame_prologue(asm.e, 32);
    if let Some(index) = entry.owned_argument() {
        let argument = asm.arg(index);
        asm.store(argument, 8);
        if entry == Entry::Suspend {
            let skip = asm.local("no_instr");
            common::emit_instr_unpark_hook(asm.e, &skip, coroutine);
        }
        let result = abi::int_result_reg(asm.e);
        asm.load(result, 8);
        asm.call("__rt_decref_mixed");
    }
    let (message, length) = (asm.arg(0), asm.arg(1));
    asm.symbol(message, "_fiber_msg_switch_signal");
    asm.li(length, 49);
    asm.call("__rt_fiber_throw_state_error");
    abi::emit_frame_restore(asm.e, 32);
    abi::emit_return(asm.e);
    asm.label("allowed");
    abi::emit_jump(asm.e, &helper);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{Platform, Target};

    /// Both architectures refuse a switch inside a signal handler and release the value it carried.
    #[test]
    fn checked_entries_refuse_and_release_on_both_architectures() {
        for (target, load) in [
            (Target::new(Platform::MacOS, Arch::AArch64), "cmp x10, #0"),
            (Target::new(Platform::Linux, Arch::AArch64), "cmp x10, #0"),
            (Target::new(Platform::Linux, Arch::X86_64), "cmp r10, 0"),
        ] {
            let mut emitter = Emitter::new(target);
            emit_fiber_checked_entries(&mut emitter);
            let text = emitter.output();
            assert!(text.contains(load), "{text}");
            for name in ["start", "resume", "throw", "suspend"] {
                assert!(text.contains(&format!("__rt_fiber_{name}_checked:")), "{text}");
            }
            assert_eq!(text.matches("__rt_fiber_throw_state_error").count(), 4, "{text}");
            assert_eq!(text.matches("__rt_decref_mixed").count(), 2, "{text}");
        }
    }
}
