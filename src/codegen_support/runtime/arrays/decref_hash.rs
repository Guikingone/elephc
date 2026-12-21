//! Purpose:
//! Emits the `__rt_decref_hash`, `__rt_decref_hash_skip` runtime helper assembly for decref hash.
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


/// Emits the `__rt_decref_hash` runtime helper.
///
/// Decrements the refcount of a heap-allocated PHP hash table.
/// Input: hash pointer in `x0` (ARM64) or `rax` (x86_64).
/// Behavior:
/// - Skips null, non-heap, and sentinel pointers immediately.
/// - Decrements refcount; if zero, tail-calls `__rt_hash_free_deep` for deep release.
/// - If refcount remains non-zero, returns without invoking cycle collection.
/// - On x86_64, additionally validates the heap magic marker before any operation.
///
/// ABI: preserves all caller-saved registers except `x0`/`rax` used for the optional
/// collector return value when a collection pass runs.
pub fn emit_decref_hash(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_decref_hash_linux_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: decref_hash ---");
    emitter.label_global("__rt_decref_hash");

    // -- null check --
    emitter.instruction("cbz x0, __rt_decref_hash_skip");                       // skip if null pointer

    // -- heap range check: x0 >= _heap_buf --
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_buf");
    emitter.instruction("sub x10, x0, x9");                                     // unsigned offset; below-base values wrap above the extent
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_off");
    emitter.instruction("ldr x9, [x9]");                                        // load the current live arena extent
    emitter.instruction("cmp x10, x9");                                         // is the pointer outside the live heap window?
    emitter.instruction("b.hs __rt_decref_hash_skip");                          // non-heap pointers need no ownership update

    // -- debug mode: reject decref on freed storage --
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_debug_enabled");
    emitter.instruction("ldr x9, [x9]");                                        // load the heap-debug enabled flag
    emitter.instruction("cbz x9, __rt_decref_hash_checked");                    // skip debug validation when heap-debug mode is disabled
    emitter.instruction("str x30, [sp, #-16]!");                                // preserve the caller return address before nested validation
    emitter.instruction("bl __rt_heap_debug_check_live");                       // ensure the hash block still has a live refcount
    emitter.instruction("ldr x30, [sp], #16");                                  // restore the caller return address after validation
    emitter.label("__rt_decref_hash_checked");

    // -- decrement refcount and check for zero --
    emitter.instruction("ldr w9, [x0, #-12]");                                  // load 32-bit refcount from the uniform heap header
    emitter.instruction("tbnz w9, #30, __rt_decref_hash_skip");                 // a saturated count (bit 30 set) is sticky: leave it untouched instead of letting a decrement free a live value
    emitter.instruction("subs w9, w9, #1");                                     // decrement refcount, set flags
    emitter.instruction("str w9, [x0, #-12]");                                  // store decremented refcount
    emitter.instruction("b.eq __rt_decref_hash_free");                          // zero refcount means the hash can be freed immediately
    emitter.instruction("ldr x10, [x0, #-8]");                                  // inspect queue membership before calling the full filter
    emitter.instruction("tbnz x10, #31, __rt_decref_hash_skip");                // an already pending identity needs no second queue slot
    emitter.instruction("b __rt_gc_note_candidate");                            // non-zero refcount stays alive until an explicit GC safe point

    // -- refcount reached zero: deep free the hash table and its owned entries --
    emitter.label("__rt_decref_hash_free");
    super::deferred_free::emit_release_or_defer(emitter, "__rt_hash_free_deep");

    emitter.label("__rt_decref_hash_skip");
    emitter.instruction("ret");                                                 // return to caller
}

/// Emits the x86_64 Linux-specific path of `__rt_decref_hash`.
///
/// Target-specific lowering for x86_64; called from `emit_decref_hash` when
/// `emitter.target.arch == Arch::X86_64`.
/// Input: hash pointer in `rax`.
/// Differences from ARM64:
/// - Uses the x86_64 heap magic marker in the high 32 bits of the header word to
///   distinguish foreign pointers from eligphc-owned hash tables.
/// - Does not use a frame pointer or callee-saved registers; preserves `rbx`, `r12`–`r15`.
/// - `__rt_hash_free_deep` is reached through a tail jump.
fn emit_decref_hash_linux_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: decref_hash ---");
    emitter.label_global("__rt_decref_hash");

    emitter.instruction("test rax, rax");                                       // skip null hash pointers immediately because they do not own heap storage
    emitter.instruction("jz __rt_decref_hash_skip");                            // null hash values need no release work
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_buf");
    emitter.instruction("mov r11, rax");                                        // preserve the payload while computing its heap-relative offset
    emitter.instruction("sub r11, r10");                                        // derive the unsigned offset; below-base values wrap huge
    emitter.instruction("cmp r11, 16");                                         // reject addresses below the first managed payload
    emitter.instruction("jb __rt_decref_hash_skip");                            // non-heap values below the managed heap are ignored
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_off");
    emitter.instruction("cmp r11, QWORD PTR [r10]");                            // is the offset at or beyond the live heap extent?
    emitter.instruction("jae __rt_decref_hash_skip");                           // pointers outside the live heap window are ignored
    emitter.instruction("mov r10, QWORD PTR [rax - 8]");                        // load the stamped x86_64 heap kind word from the uniform header
    emitter.instruction("shr r10, 32");                                         // isolate the high-word heap marker used by the x86_64 heap wrapper
    emitter.instruction(&format!("cmp r10d, 0x{:x}", crate::codegen_support::sentinels::X86_64_HEAP_MAGIC_HI32)); // ignore foreign pointers that do not carry the elephc x86_64 heap marker
    emitter.instruction("jne __rt_decref_hash_skip");                           // only elephc-owned hash tables participate in x86_64 decref bookkeeping
    emitter.instruction("mov r10d, DWORD PTR [rax - 12]");                      // load the 32-bit hash refcount from the uniform heap header
    emitter.instruction("test r10d, 0x40000000");                               // is the count saturated? (bit 30 set; bit 31 is the destruction flag)
    emitter.instruction("jnz __rt_decref_hash_skip");                           // a saturated count (bit 30 set) is sticky: leave it untouched instead of letting a decrement free a live value
    emitter.instruction("sub r10d, 1");                                         // decrement the hash refcount for the releasing x86_64 owner
    emitter.instruction("mov DWORD PTR [rax - 12], r10d");                      // store the decremented hash refcount back into the uniform heap header
    emitter.instruction("jz __rt_decref_hash_free");                            // zero refcount means the hash and its owned entries can be released now
    emitter.instruction("mov r10, QWORD PTR [rax - 8]");                        // inspect queue membership before calling the full filter
    emitter.instruction("test r10d, 0x80000000");                               // is this identity already in the pending-root queue?
    emitter.instruction("jnz __rt_decref_hash_skip");                           // an already pending identity needs no second queue slot
    emitter.instruction("jmp __rt_gc_note_candidate");                          // non-zero refcount stays alive until an explicit GC safe point
    emitter.label("__rt_decref_hash_skip");
    emitter.instruction("ret");                                                 // nothing else needs to happen for non-zero refcounts or foreign pointers

    emitter.label("__rt_decref_hash_free");
    super::deferred_free::emit_release_or_defer(emitter, "__rt_hash_free_deep");
}
