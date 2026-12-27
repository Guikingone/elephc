//! Purpose:
//! Emits `__rt_mixed_lend_container` and `__rt_mixed_settle_container`: a boxed local keeps its
//! container while an element write that may throw consumes it.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::arrays`.
//! - `FunctionContext::lend_mutated_source_local_owner()` and `settle_mutated_source_local_owner()`.
//!
//! Key details:
//! - A container loaded from a boxed local has two owners, the box and the load. The write consumes
//!   one and copies a container that has another, so the lend folds both into the box's: the write
//!   sees an exclusive container, and a refused value leaves the local as it was.
//! - The loan is marked in the box's high payload word, which array and hash boxes do not use. A
//!   write that throws leaves the mark behind; the next lend clears it.
//! - A box or container with further owners lends nothing: the write separates its own copy.
//! - After the write the container belongs to the returned pointer, so settling a loan empties the
//!   box before releasing it.

use super::hash_layout::PINS_OFFSET;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Emits both helpers for the current target.
///
/// Lend: x0/rax = box or null, x1/rsi = the container loaded from it. Settle: x0/rax = box or
/// null, released. Neither returns a value.
pub fn emit_mixed_container_loan(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: mixed_container_loan ---");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.label_global("__rt_mixed_lend_container");
            emitter.instruction("cbz x0, __rt_mixed_lend_container_done");      // an empty slot lends nothing
            emitter.instruction("ldr x9, [x0]");                                // load the box's runtime tag
            emitter.instruction("sub x10, x9, #4");                             // array and hash tags are consecutive
            emitter.instruction("cmp x10, #1");                                 // does the box hold a container?
            emitter.instruction("b.hi __rt_mixed_lend_container_done");         // other payloads have nothing to lend
            emitter.instruction("str xzr, [x0, #16]");                          // forget a loan a thrown write never settled
            emitter.instruction("ldr w10, [x0, #-12]");                         // count the owners of the box
            emitter.instruction("cmp w10, #1");                                 // a shared box keeps its container for its other owners
            emitter.instruction("b.ne __rt_mixed_lend_container_done");         // the helper separates that container itself
            emitter.instruction("ldr x10, [x0, #8]");                           // load the boxed container
            emitter.instruction("cmp x10, x1");                                 // is it the container the write received?
            emitter.instruction("b.ne __rt_mixed_lend_container_done");         // a converted container has its own owner
            emitter.instruction("ldr w10, [x1, #-12]");                         // count the owners of the container
            emitter.instruction("mov w11, w10");                                // start from every counted owner
            emitter.instruction("cmp x9, #5");                                  // only hashes carry lifetime pins
            emitter.instruction("b.ne __rt_mixed_lend_container_counted");      // an indexed array has PHP owners only
            emitter.instruction(&format!("ldr x9, [x1, #{PINS_OFFSET}]"));      // count the internal roots that do not own a PHP value
            emitter.instruction("sub w11, w11, w9");                            // keep the PHP owners alone
            emitter.label("__rt_mixed_lend_container_counted");
            emitter.instruction("cmp w11, #2");                                 // are the box and the load the only two owners?
            emitter.instruction("b.ne __rt_mixed_lend_container_done");         // another owner forces a copy anyway
            emitter.instruction("sub w10, w10, #1");                            // fold the load's owner into the box's
            emitter.instruction("str w10, [x1, #-12]");                         // the write now sees an exclusive container
            emitter.instruction("mov x9, #1");                                  // mark the loan
            emitter.instruction("str x9, [x0, #16]");                           // containers do not use the high payload word
            emitter.label("__rt_mixed_lend_container_done");
            emitter.instruction("ret");                                         // the box stays in its slot during the write
            emitter.label_global("__rt_mixed_settle_container");
            emitter.instruction("cbz x0, __rt_mixed_settle_container_done");    // an empty slot has nothing to settle
            emitter.instruction("ldr x9, [x0]");                                // load the box's runtime tag
            emitter.instruction("sub x10, x9, #4");                             // array and hash tags are consecutive
            emitter.instruction("cmp x10, #1");                                 // does the box hold a container?
            emitter.instruction("b.hi __rt_mixed_settle_container_release");    // any other box is simply released
            emitter.instruction("ldr x9, [x0, #16]");                           // load the loan mark
            emitter.instruction("cbz x9, __rt_mixed_settle_container_release"); // a box that lent nothing releases its container
            emitter.instruction("mov x9, #8");                                  // runtime value tag 8 = null
            emitter.instruction("str x9, [x0]");                                // the write consumed the container: the box holds none
            emitter.instruction("stp xzr, xzr, [x0, #8]");                      // clear the payload and the loan mark
            emitter.label("__rt_mixed_settle_container_release");
            emitter.instruction("b __rt_decref_mixed");                         // release the box, emptied or not
            emitter.label("__rt_mixed_settle_container_done");
            emitter.instruction("ret");                                         // nothing was released
        }
        Arch::X86_64 => {
            emitter.label_global("__rt_mixed_lend_container");
            emitter.instruction("test rax, rax");                               // an empty slot lends nothing
            emitter.instruction("jz __rt_mixed_lend_container_done");           // leave the container to the load
            emitter.instruction("mov r10, QWORD PTR [rax]");                    // load the box's runtime tag
            emitter.instruction("lea r11, [r10 - 4]");                          // array and hash tags are consecutive
            emitter.instruction("cmp r11, 1");                                  // does the box hold a container?
            emitter.instruction("ja __rt_mixed_lend_container_done");           // other payloads have nothing to lend
            emitter.instruction("mov QWORD PTR [rax + 16], 0");                 // forget a loan a thrown write never settled
            emitter.instruction("cmp DWORD PTR [rax - 12], 1");                 // a shared box keeps its container for its other owners
            emitter.instruction("jne __rt_mixed_lend_container_done");          // the helper separates that container itself
            emitter.instruction("cmp QWORD PTR [rax + 8], rsi");                // is it the container the write received?
            emitter.instruction("jne __rt_mixed_lend_container_done");          // a converted container has its own owner
            emitter.instruction("mov r11d, DWORD PTR [rsi - 12]");              // count the owners of the container
            emitter.instruction("cmp r10, 5");                                  // only hashes carry lifetime pins
            emitter.instruction("jne __rt_mixed_lend_container_counted");       // an indexed array has PHP owners only
            emitter.instruction(&format!("sub r11, QWORD PTR [rsi + {PINS_OFFSET}]")); // exclude the internal roots that do not own a PHP value
            emitter.label("__rt_mixed_lend_container_counted");
            emitter.instruction("cmp r11, 2");                                  // are the box and the load the only two owners?
            emitter.instruction("jne __rt_mixed_lend_container_done");          // another owner forces a copy anyway
            emitter.instruction("sub DWORD PTR [rsi - 12], 1");                 // fold the load's owner into the box's
            emitter.instruction("mov QWORD PTR [rax + 16], 1");                 // mark the loan in the word containers do not use
            emitter.label("__rt_mixed_lend_container_done");
            emitter.instruction("ret");                                         // the box stays in its slot during the write
            emitter.label_global("__rt_mixed_settle_container");
            emitter.instruction("test rax, rax");                               // an empty slot has nothing to settle
            emitter.instruction("jz __rt_mixed_settle_container_done");         // nothing to release
            emitter.instruction("mov r10, QWORD PTR [rax]");                    // load the box's runtime tag
            emitter.instruction("sub r10, 4");                                  // array and hash tags are consecutive
            emitter.instruction("cmp r10, 1");                                  // does the box hold a container?
            emitter.instruction("ja __rt_mixed_settle_container_release");      // any other box is simply released
            emitter.instruction("cmp QWORD PTR [rax + 16], 0");                 // did the box lend its container?
            emitter.instruction("je __rt_mixed_settle_container_release");      // a box that lent nothing releases its container
            emitter.instruction("mov QWORD PTR [rax], 8");                      // the write consumed the container: the box holds null
            emitter.instruction("mov QWORD PTR [rax + 8], 0");                  // clear the payload
            emitter.instruction("mov QWORD PTR [rax + 16], 0");                 // clear the loan mark
            emitter.label("__rt_mixed_settle_container_release");
            emitter.instruction("jmp __rt_decref_mixed");                       // release the box, emptied or not
            emitter.label("__rt_mixed_settle_container_done");
            emitter.instruction("ret");                                         // nothing was released
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{Platform, Target};

    /// Both targets lend only an exclusive box's container and empty the box when settling.
    #[test]
    fn loan_folds_one_owner_and_settles_an_emptied_box() {
        for (target, fold, mark, empty) in [
            (Target::new(Platform::MacOS, Arch::AArch64), "str w10, [x1, #-12]", "str x9, [x0, #16]", "stp xzr, xzr, [x0, #8]"),
            (Target::new(Platform::Linux, Arch::AArch64), "str w10, [x1, #-12]", "str x9, [x0, #16]", "stp xzr, xzr, [x0, #8]"),
            (Target::new(Platform::Linux, Arch::X86_64), "sub DWORD PTR [rsi - 12], 1", "mov QWORD PTR [rax + 16], 1", "mov QWORD PTR [rax], 8"),
        ] {
            let mut emitter = Emitter::new(target);
            emit_mixed_container_loan(&mut emitter);
            let asm = emitter.output();
            let (lend, settle) = asm.split_once("__rt_mixed_settle_container:").expect("both helpers");
            assert!(lend.find(fold).expect("owner folded") < lend.find(mark).expect("loan marked"), "{target}");
            assert!(settle.find(empty).expect("box emptied") < settle.rfind("__rt_decref_mixed").expect("box released"), "{target}");
        }
    }
}
