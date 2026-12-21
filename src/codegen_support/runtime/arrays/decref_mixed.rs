//! Purpose:
//! Emits the `__rt_decref_mixed`, `__rt_decref_mixed_skip` runtime helper assembly for decref mixed.
//! Keeps PHP array/hash storage, heap ownership, and target-specific ABI variants in one focused emitter.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::arrays`.
//!
//! Key details:
//! - Decrement helpers are release paths for refcounted values; cycle collection
//!   runs only from explicit safe points after PHP-visible roots are updated.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;


/// Emits the `__rt_decref_mixed` runtime helper for the current target.
///
/// # Arguments
/// * `emitter` - The assembly emitter to write instructions into.
///
/// # Behavior
/// - On ARM64: validates the pointer lies within the managed heap, decrements the refcount
///   from the mixed cell header, and calls `__rt_mixed_free_deep` to release the payload
///   when the refcount reaches zero.
/// - On x86_64: validates the pointer is in-bounds with the correct heap magic header,
///   decrements the refcount, and tail-calls `__rt_mixed_free_deep` on zero refcount.
///
/// # ABI
/// - ARM64: input pointer in `x0`; clobbers `x9`, `x10`; preserves `x30` (link register).
/// - x86_64: input pointer in `rax`; clobbers `r10`, `r11`.
pub fn emit_decref_mixed(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_decref_mixed_linux_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: decref_mixed ---");
    emitter.label_global("__rt_decref_mixed");

    emitter.instruction("cbz x0, __rt_decref_mixed_skip");                      // skip null mixed pointers immediately
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_buf");
    emitter.instruction("sub x10, x0, x9");                                     // unsigned offset; below-base values wrap above the extent
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_off");
    emitter.instruction("ldr x9, [x9]");                                        // load the current live arena extent
    emitter.instruction("cmp x10, x9");                                         // is the pointer outside the live heap window?
    emitter.instruction("b.hs __rt_decref_mixed_skip");                         // non-heap pointers need no ownership update

    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_debug_enabled");
    emitter.instruction("ldr x9, [x9]");                                        // load the heap-debug enabled flag
    emitter.instruction("cbz x9, __rt_decref_mixed_checked");                   // skip debug validation when heap-debug mode is disabled
    emitter.instruction("str x30, [sp, #-16]!");                                // preserve return address before nested validation
    emitter.instruction("bl __rt_heap_debug_check_live");                       // ensure the mixed cell is still live
    emitter.instruction("ldr x30, [sp], #16");                                  // restore return address after validation
    emitter.label("__rt_decref_mixed_checked");

    emitter.instruction("ldr w9, [x0, #-12]");                                  // load the mixed cell refcount from the uniform header
    emitter.instruction("tbnz w9, #30, __rt_decref_mixed_skip");                // a saturated count (bit 30 set) is sticky: leave it untouched instead of letting a decrement free a live value
    emitter.instruction("subs w9, w9, #1");                                     // decrement the mixed cell refcount and set flags
    emitter.instruction("str w9, [x0, #-12]");                                  // store the decremented mixed cell refcount
    emitter.instruction("b.eq __rt_decref_mixed_free");                         // zero refcount means the boxed payload can be released now
    // Scalar, string and null Mixed cells own no graph children, so they can never belong
    // to a reference cycle; queue only cells whose payload tag can own a graph edge.
    emitter.instruction("ldr w9, [x0]");                                        // the boxed Mixed cell's runtime payload tag
    emitter.instruction("cmp w9, #4");                                          // scalar tags 0..3 own no children
    emitter.instruction("b.lo __rt_decref_mixed_skip");                         // a scalar box cannot form a cycle
    emitter.instruction("cmp w9, #7");                                          // arrays, hashes, objects and nested Mixed cells occupy tags 4..7
    emitter.instruction("b.ls __rt_decref_mixed_queue");                        // graph-bearing tags stay alive until an explicit GC safe point
    emitter.instruction("cmp w9, #10");                                         // callable descriptors own managed capture graphs
    emitter.instruction("b.ne __rt_decref_mixed_skip");                         // null (8), resource (9) and marker tags cannot own PHP graph children
    emitter.label("__rt_decref_mixed_queue");
    emitter.instruction("ldr x10, [x0, #-8]");                                  // inspect queue membership before calling the full filter
    emitter.instruction("tbnz x10, #31, __rt_decref_mixed_skip");               // an already pending identity needs no second queue slot
    emitter.instruction("b __rt_gc_note_candidate");                            // queue graph-bearing boxes for cycle discovery

    emitter.label("__rt_decref_mixed_free");
    super::deferred_free::emit_release_or_defer(emitter, "__rt_mixed_free_deep");

    emitter.label("__rt_decref_mixed_skip");
    emitter.instruction("ret");                                                 // nothing to release
}

/// Emits the `__rt_decref_mixed` runtime helper for the x86_64 Linux ABI.
///
/// # Arguments
/// * `emitter` - The assembly emitter to write instructions into.
///
/// # Behavior
/// - Skips null pointers and values below the managed heap base.
/// - Validates the pointer is within the live heap window and carries the
///   x86_64 heap magic marker in the high 32 bits of the header word.
/// - Decrements the refcount and leaves cycle collection to explicit safe points.
/// - Tail-calls `__rt_mixed_free_deep` on zero refcount.
///
/// # ABI
/// - Input pointer in `rax`; clobbers `r10`, `r11`; returns via `ret`.
fn emit_decref_mixed_linux_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: decref_mixed ---");
    emitter.label_global("__rt_decref_mixed");

    emitter.instruction("test rax, rax");                                       // skip null mixed pointers immediately because they do not own heap storage
    emitter.instruction("jz __rt_decref_mixed_skip");                           // null mixed values need no release work
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_buf");
    emitter.instruction("mov r11, rax");                                        // preserve the payload while computing its heap-relative offset
    emitter.instruction("sub r11, r10");                                        // derive the unsigned offset; below-base values wrap huge
    emitter.instruction("cmp r11, 16");                                         // reject addresses below the first managed payload
    emitter.instruction("jb __rt_decref_mixed_skip");                           // non-heap values below the managed heap are ignored
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_off");
    emitter.instruction("cmp r11, QWORD PTR [r10]");                            // is the offset at or beyond the live heap extent?
    emitter.instruction("jae __rt_decref_mixed_skip");                          // pointers outside the live heap window are ignored
    emitter.instruction("mov r10, QWORD PTR [rax - 8]");                        // load the stamped x86_64 heap kind word from the uniform header
    emitter.instruction("shr r10, 32");                                         // isolate the high-word heap marker used by the x86_64 heap wrapper
    emitter.instruction(&format!("cmp r10d, 0x{:x}", crate::codegen_support::sentinels::X86_64_HEAP_MAGIC_HI32)); // ignore foreign pointers that do not carry the elephc x86_64 heap marker
    emitter.instruction("jne __rt_decref_mixed_skip");                          // only elephc-owned mixed boxes participate in x86_64 decref bookkeeping
    emitter.instruction("mov r10d, DWORD PTR [rax - 12]");                      // load the 32-bit mixed-box refcount from the uniform heap header
    emitter.instruction("test r10d, 0x40000000");                               // is the count saturated? (bit 30 set; bit 31 is the destruction flag)
    emitter.instruction("jnz __rt_decref_mixed_skip");                          // a saturated count (bit 30 set) is sticky: leave it untouched instead of letting a decrement free a live value
    emitter.instruction("sub r10d, 1");                                         // decrement the mixed-box refcount for the releasing x86_64 owner
    emitter.instruction("mov DWORD PTR [rax - 12], r10d");                      // store the decremented mixed-box refcount back into the uniform heap header
    emitter.instruction("jz __rt_decref_mixed_free");                           // zero refcount means the boxed payload can be released now
    // Scalar, string and null Mixed cells own no graph children, so they can never belong
    // to a reference cycle; queue only cells whose payload tag can own a graph edge.
    emitter.instruction("mov r10d, DWORD PTR [rax]");                           // the boxed Mixed cell's runtime payload tag
    emitter.instruction("cmp r10d, 4");                                         // scalar tags 0..3 own no children
    emitter.instruction("jb __rt_decref_mixed_skip");                           // a scalar box cannot form a cycle
    emitter.instruction("cmp r10d, 7");                                         // arrays, hashes, objects and nested Mixed cells occupy tags 4..7
    emitter.instruction("jbe __rt_decref_mixed_queue");                         // graph-bearing tags stay alive until an explicit GC safe point
    emitter.instruction("cmp r10d, 10");                                        // callable descriptors own managed capture graphs
    emitter.instruction("jne __rt_decref_mixed_skip");                          // null (8), resource (9) and marker tags cannot own PHP graph children
    emitter.label("__rt_decref_mixed_queue");
    emitter.instruction("mov r10, QWORD PTR [rax - 8]");                        // inspect queue membership before calling the full filter
    emitter.instruction("test r10d, 0x80000000");                               // is this identity already in the pending-root queue?
    emitter.instruction("jnz __rt_decref_mixed_skip");                          // an already pending identity needs no second queue slot
    emitter.instruction("jmp __rt_gc_note_candidate");                          // queue graph-bearing boxes for cycle discovery
    emitter.label("__rt_decref_mixed_skip");
    emitter.instruction("ret");                                                 // nothing else needs to happen for non-zero refcounts or foreign pointers

    emitter.label("__rt_decref_mixed_free");
    super::deferred_free::emit_release_or_defer(emitter, "__rt_mixed_free_deep");
}
