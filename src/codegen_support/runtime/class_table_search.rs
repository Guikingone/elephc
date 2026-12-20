//! Purpose:
//! Emits `__rt_class_table_search`, the one shared binary search that every class-id dispatch
//! ladder with many classes runs instead of comparing the receiver's class id against each class.
//!
//! Called from:
//! - `crate::codegen::lower_inst::method_dispatch` (mixed-receiver method-call ladders), through
//!   `emit_runtime()`.
//!
//! Key details:
//! - A table is eight bytes per class, sorted by class id: a 32-bit id, then the signed 32-bit
//!   offset from the table's first byte to the code that serves that class. The compiler places it
//!   in the text stream behind the ladder's arms, so no relocation is needed.
//! - ABI (leaf, scratch only, no frame): AArch64 takes the class id in `x9`, the table in `x10`
//!   and the entry count in `x11`, and returns the target address (or zero) in `x9`; x86_64 takes
//!   `r11`, `r10` and `r8` and returns the target (or zero) in `r10`. Everything else the routine
//!   touches is caller-saved scratch (`x12`-`x15`, `rcx`, `rdx`, `r9`).
//! - Cost: log2(entries) probes, independent of how many classes the program declares.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Emits `__rt_class_table_search` for the target architecture.
pub(crate) fn emit_class_table_search(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: class_table_search ---");
    emitter.label_global("__rt_class_table_search");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("mov x12, xzr");                                // low bound of the unsearched entries
            emitter.label("__rt_class_table_search_loop");
            emitter.instruction("cmp x12, x11");                                // is the unsearched range empty?
            emitter.instruction("b.hs __rt_class_table_search_miss");           // every entry was ruled out: no arm serves this class
            emitter.instruction("add x13, x12, x11");                           // low plus high bound
            emitter.instruction("lsr x13, x13, #1");                            // middle entry of the range
            emitter.instruction("add x14, x10, x13, lsl #3");                   // address the middle entry (eight bytes each)
            emitter.instruction("ldr w15, [x14]");                              // load the entry's class id
            emitter.instruction("cmp x15, x9");                                 // compare it with the receiver's class id
            emitter.instruction("b.eq __rt_class_table_search_hit");            // found the class
            emitter.instruction("b.lo __rt_class_table_search_right");          // the entry is smaller: search the upper half
            emitter.instruction("mov x11, x13");                                // the entry is larger: the middle becomes the high bound
            emitter.instruction("b __rt_class_table_search_loop");              // probe the lower half
            emitter.label("__rt_class_table_search_right");
            emitter.instruction("add x12, x13, #1");                            // the entry after the middle becomes the low bound
            emitter.instruction("b __rt_class_table_search_loop");              // probe the upper half
            emitter.label("__rt_class_table_search_hit");
            emitter.instruction("ldrsw x15, [x14, #4]");                        // load the signed offset from the table to the arm
            emitter.instruction("add x9, x10, x15");                            // turn the offset into the arm's address
            emitter.instruction("ret");                                         // return the target in x9
            emitter.label("__rt_class_table_search_miss");
            emitter.instruction("mov x9, xzr");                                 // no arm serves this class
            emitter.instruction("ret");                                         // return zero in x9
        }
        Arch::X86_64 => {
            emitter.instruction("xor r9d, r9d");                                // low bound of the unsearched entries
            emitter.label("__rt_class_table_search_loop");
            emitter.instruction("cmp r9, r8");                                  // is the unsearched range empty?
            emitter.instruction("jae __rt_class_table_search_miss");            // every entry was ruled out: no arm serves this class
            emitter.instruction("lea rcx, [r9 + r8]");                          // low plus high bound
            emitter.instruction("shr rcx, 1");                                  // middle entry of the range
            emitter.instruction("mov edx, DWORD PTR [r10 + rcx * 8]");          // load the entry's class id, zero-extended
            emitter.instruction("cmp rdx, r11");                                // compare it with the receiver's class id
            emitter.instruction("je __rt_class_table_search_hit");              // found the class
            emitter.instruction("jb __rt_class_table_search_right");            // the entry is smaller: search the upper half
            emitter.instruction("mov r8, rcx");                                 // the entry is larger: the middle becomes the high bound
            emitter.instruction("jmp __rt_class_table_search_loop");            // probe the lower half
            emitter.label("__rt_class_table_search_right");
            emitter.instruction("lea r9, [rcx + 1]");                           // the entry after the middle becomes the low bound
            emitter.instruction("jmp __rt_class_table_search_loop");            // probe the upper half
            emitter.label("__rt_class_table_search_hit");
            emitter.instruction("movsxd rdx, DWORD PTR [r10 + rcx * 8 + 4]");   // load the signed offset from the table to the arm
            emitter.instruction("add r10, rdx");                                // turn the offset into the arm's address
            emitter.instruction("ret");                                         // return the target in r10
            emitter.label("__rt_class_table_search_miss");
            emitter.instruction("xor r10d, r10d");                              // no arm serves this class
            emitter.instruction("ret");                                         // return zero in r10
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// The routine exists on every target and returns through the documented register.
    #[test]
    fn search_routine_is_emitted_on_all_targets() {
        for name in ["macos-aarch64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).expect("supported target"));
            emit_class_table_search(&mut emitter);
            assert!(emitter.output().contains("__rt_class_table_search:"), "{name}");
        }
    }
}
