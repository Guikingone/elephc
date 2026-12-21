//! Purpose:
//! Emits the `__rt_incref`, `__rt_incref_skip` runtime helper assembly for incref.
//! Keeps PHP array/hash storage, heap ownership, and target-specific ABI variants in one focused emitter.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::arrays`.
//!
//! Key details:
//! - Increment helpers must recognize runtime heap kinds and avoid touching persistent or null-like values.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;


/// Emits the `__rt_incref` runtime helper.
///
/// Increments the refcount of a heap-allocated value passed in `x0`/`rax`. The pointer is preserved:
/// callers keep using it after the call without saving it around the helper.
/// Guards against null pointers, non-heap pointers, persistent storage, and freed blocks
/// (when heap-debug is enabled). Skips all validation for values outside the managed heap.
///
/// On ARM64: range-checks the pointer against `_heap_buf`/`_heap_off`, optionally calls
/// `__rt_heap_debug_check_live`, then loads the 32-bit refcount from `[x0, #-12]`, increments it,
/// and stores it back.
///
/// On x86_64 Linux: delegates to `emit_incref_linux_x86_64`.
pub fn emit_incref(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_incref_linux_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: incref ---");
    emitter.label_global("__rt_incref");

    // -- null check --
    emitter.instruction("cbz x0, __rt_incref_skip");                            // skip if null pointer

    // -- heap range check: x0 >= _heap_buf --
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_buf");
    emitter.instruction("sub x10, x0, x9");                                     // unsigned offset; below-base values wrap above the extent
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_off");
    emitter.instruction("ldr x9, [x9]");                                        // load the current live arena extent
    emitter.instruction("cmp x10, x9");                                         // is the pointer outside the live heap window?
    emitter.instruction("b.hs __rt_incref_skip");                               // non-heap pointers need no ownership update

    // -- debug mode: reject incref on freed storage --
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_debug_enabled");
    emitter.instruction("ldr x9, [x9]");                                        // load the heap-debug enabled flag
    emitter.instruction("cbz x9, __rt_incref_checked");                         // skip debug validation when heap-debug mode is disabled
    emitter.instruction("stp x0, x30, [sp, #-16]!");                            // preserve the heap pointer (callers rely on x0 surviving) and the return address
    emitter.instruction("bl __rt_heap_debug_check_live");                       // ensure the referenced heap block still has a live refcount
    emitter.instruction("ldp x0, x30, [sp], #16");                              // restore the heap pointer and the return address after validation
    emitter.label("__rt_incref_checked");

    // -- increment refcount --
    emitter.instruction("ldr w9, [x0, #-12]");                                  // load 32-bit refcount from the uniform heap header
    emitter.instruction("tbnz w9, #30, __rt_incref_skip");                      // a count with bit 30 set is saturated and sticky: leave it untouched (bit 31 is the destruction flag) so it never wraps and frees a live object
    emitter.instruction("add w9, w9, #1");                                      // increment refcount; saturation stops it at 0x40000000, below the destruction flag
    emitter.instruction("str w9, [x0, #-12]");                                  // store incremented refcount

    emitter.label("__rt_incref_skip");
    emitter.instruction("ret");                                                 // return to caller
}

/// Emits the x86_64 Linux variant of the `__rt_incref` runtime helper.
fn emit_incref_linux_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: incref ---");
    emitter.label_global("__rt_incref");
    emitter.instruction("test rax, rax");                                       // ignore null pointers so borrowed non-values do not participate in refcount traffic
    emitter.instruction("jz __rt_incref_skip");                                 // null payloads do not own heap storage and therefore need no refcount update
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_buf");
    emitter.instruction("mov r11, rax");                                        // preserve the payload while computing its heap-relative offset
    emitter.instruction("sub r11, r10");                                        // derive the unsigned offset; below-base values wrap huge
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_off");
    emitter.instruction("cmp r11, QWORD PTR [r10]");                            // is the offset at or beyond the live heap extent?
    emitter.instruction("jae __rt_incref_skip");                                // pointers outside the live heap window are ignored
    emitter.instruction("mov r10, QWORD PTR [rax - 8]");                        // load the stamped x86_64 heap kind word from the uniform header
    emitter.instruction("shr r10, 32");                                         // isolate the high-word heap marker used by the x86_64 heap wrapper
    emitter.instruction(&format!("cmp r10d, 0x{:x}", crate::codegen_support::sentinels::X86_64_HEAP_MAGIC_HI32)); // verify that the payload is owned by the x86_64 heap wrapper before mutating refcount state
    emitter.instruction("jne __rt_incref_skip");                                // skip static strings or foreign pointers that do not carry elephc heap headers
    crate::codegen_support::abi::emit_symbol_address(emitter, "r11", "_heap_debug_enabled");
    emitter.instruction("mov r11, QWORD PTR [r11]");                            // load the heap-debug enabled flag before mutating the x86_64 refcount
    emitter.instruction("test r11, r11");                                       // is heap-debug live validation enabled for incref?
    emitter.instruction("jz __rt_incref_checked");                              // skip the nested live-check helper when heap-debug mode is disabled
    crate::codegen_support::abi::emit_push_reg(emitter, "rax");                 // preserve the heap pointer (callers rely on rax surviving) in an aligned slot
    emitter.instruction("call __rt_heap_debug_check_live");                     // ensure the referenced heap block still looks live before incrementing its refcount
    crate::codegen_support::abi::emit_pop_reg(emitter, "rax");                  // restore the heap pointer after validation
    emitter.label("__rt_incref_checked");
    emitter.instruction("mov r10d, DWORD PTR [rax - 12]");                      // load the 32-bit refcount stored in the uniform heap header
    emitter.instruction("test r10d, 0x40000000");                               // is the count saturated? (bit 30 set; bit 31 is the destruction flag)
    emitter.instruction("jnz __rt_incref_skip");                                // a count with bit 30 set is saturated and sticky: leave it untouched (bit 31 is the destruction flag) so it never wraps and frees a live object
    emitter.instruction("add r10d, 1");                                         // increment the refcount for the additional x86_64 heap owner; saturation stops it at 0x40000000
    emitter.instruction("mov DWORD PTR [rax - 12], r10d");                      // store the incremented refcount back into the uniform heap header
    emitter.label("__rt_incref_skip");
    emitter.instruction("ret");                                                 // return to the caller after the optional refcount increment
}
