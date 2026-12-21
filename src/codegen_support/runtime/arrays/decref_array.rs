//! Purpose:
//! Emits the `__rt_decref_array`, `__rt_decref_array_skip` runtime helper assembly for decref array.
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


/// Emits the `__rt_decref_array` runtime helper.
pub fn emit_decref_array(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_decref_array_linux_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: decref_array ---");
    emitter.label_global("__rt_decref_array");

    // -- null check --
    emitter.instruction("cbz x0, __rt_decref_array_skip");                      // skip if null pointer

    // -- heap range check: x0 >= _heap_buf --
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_buf");
    emitter.instruction("sub x10, x0, x9");                                     // unsigned offset; below-base values wrap above the extent
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_off");
    emitter.instruction("ldr x9, [x9]");                                        // load the current live arena extent
    emitter.instruction("cmp x10, x9");                                         // is the pointer outside the live heap window?
    emitter.instruction("b.hs __rt_decref_array_skip");                         // non-heap pointers need no ownership update

    // -- a statically indexed array may have been promoted to hash storage by a Mixed key --
    emitter.instruction("ldr x11, [x0, #-8]");                                  // load the uniform heap kind word before choosing the deep-free contract
    emitter.instruction("and x11, x11, #0xff");                                 // isolate the low-byte runtime storage kind
    emitter.instruction("cmp x11, #3");                                         // kind 3 is associative hash storage
    emitter.instruction("b.ne __rt_decref_array_kind_checked");                 // ordinary indexed storage keeps the indexed release path
    emitter.instruction("b __rt_decref_hash");                                  // release promoted storage with the hash entry walker
    emitter.label("__rt_decref_array_kind_checked");

    // -- debug mode: reject decref on freed storage --
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_debug_enabled");
    emitter.instruction("ldr x9, [x9]");                                        // load the heap-debug enabled flag
    emitter.instruction("cbz x9, __rt_decref_array_checked");                   // skip debug validation when heap-debug mode is disabled
    emitter.instruction("str x30, [sp, #-16]!");                                // preserve the caller return address before nested validation
    emitter.instruction("bl __rt_heap_debug_check_live");                       // ensure the array block still has a live refcount
    emitter.instruction("ldr x30, [sp], #16");                                  // restore the caller return address after validation
    emitter.label("__rt_decref_array_checked");

    // -- decrement refcount and check for zero --
    emitter.instruction("ldr w9, [x0, #-12]");                                  // load 32-bit refcount from the uniform heap header
    emitter.instruction("tbnz w9, #30, __rt_decref_array_skip");                // a saturated count (bit 30 set) is sticky: leave it untouched instead of letting a decrement free a live value
    emitter.instruction("subs w9, w9, #1");                                     // decrement refcount, set flags
    emitter.instruction("str w9, [x0, #-12]");                                  // store decremented refcount
    emitter.instruction("b.eq __rt_decref_array_free");                         // zero refcount means the array can be freed immediately
    emitter.instruction("ldr x10, [x0, #-8]");                                  // inspect queue membership before calling the full filter
    emitter.instruction("tbnz x10, #31, __rt_decref_array_skip");               // an already pending identity needs no second queue slot
    emitter.instruction("b __rt_gc_note_candidate");                            // non-zero refcount stays alive until an explicit GC safe point

    // -- refcount reached zero: deep free the array --
    emitter.label("__rt_decref_array_free");
    super::deferred_free::emit_release_or_defer(emitter, "__rt_array_free_deep");

    emitter.label("__rt_decref_array_skip");
    emitter.instruction("ret");                                                 // return to caller
}

/// Emits the x86_64 Linux variant of the `__rt_decref_array` runtime helper.
///
/// Uses the OS x86_64 ABI: array pointer in `rax`, preserves all caller-saved registers,
/// and calls `__rt_array_free_deep` when the array's refcount reaches zero.
fn emit_decref_array_linux_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: decref_array ---");
    emitter.label_global("__rt_decref_array");

    emitter.instruction("test rax, rax");                                       // skip null array pointers so non-values do not participate in refcount traffic
    emitter.instruction("jz __rt_decref_array_skip");                           // null array pointers need no heap refcount update
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_buf");
    emitter.instruction("mov r11, rax");                                        // preserve the payload while computing its heap-relative offset
    emitter.instruction("sub r11, r10");                                        // derive the unsigned offset; below-base values wrap huge
    emitter.instruction("cmp r11, 16");                                         // reject addresses below the first managed payload
    emitter.instruction("jb __rt_decref_array_skip");                           // non-heap values below the managed heap are ignored
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_off");
    emitter.instruction("cmp r11, QWORD PTR [r10]");                            // is the offset at or beyond the live heap extent?
    emitter.instruction("jae __rt_decref_array_skip");                          // pointers outside the live heap window are ignored
    emitter.instruction("mov r10, QWORD PTR [rax - 8]");                        // load the stamped x86_64 heap kind word from the uniform header
    emitter.instruction("mov r11, r10");                                        // preserve the low-byte runtime kind before checking the high-word marker
    emitter.instruction("shr r10, 32");                                         // isolate the high-word heap marker used by the x86_64 heap wrapper
    emitter.instruction(&format!("cmp r10d, 0x{:x}", crate::codegen_support::sentinels::X86_64_HEAP_MAGIC_HI32)); // verify that the payload is owned by the x86_64 heap wrapper before mutating refcount state
    emitter.instruction("jne __rt_decref_array_skip");                          // skip foreign/static pointers that do not carry elephc heap headers
    emitter.instruction("and r11, 0xff");                                       // isolate the runtime storage kind from the preserved header word
    emitter.instruction("cmp r11, 3");                                          // kind 3 is associative hash storage behind a static Array type
    emitter.instruction("je __rt_decref_hash");                                 // release promoted storage with the hash entry walker
    emitter.instruction("mov r10d, DWORD PTR [rax - 12]");                      // load the 32-bit refcount stored in the uniform heap header
    emitter.instruction("test r10d, 0x40000000");                               // is the count saturated? (bit 30 set; bit 31 is the destruction flag)
    emitter.instruction("jnz __rt_decref_array_skip");                          // a saturated count (bit 30 set) is sticky: leave it untouched instead of letting a decrement free a live value
    emitter.instruction("sub r10d, 1");                                         // decrement the refcount for the array owner that is going away
    emitter.instruction("mov DWORD PTR [rax - 12], r10d");                      // persist the decremented array refcount in the uniform heap header
    emitter.instruction("jz __rt_decref_array_free");                           // zero refcount means the indexed array can be deep-freed immediately
    emitter.instruction("mov r10, QWORD PTR [rax - 8]");                        // inspect queue membership before calling the full filter
    emitter.instruction("test r10d, 0x80000000");                               // is this identity already in the pending-root queue?
    emitter.instruction("jnz __rt_decref_array_skip");                          // an already pending identity needs no second queue slot
    emitter.instruction("jmp __rt_gc_note_candidate");                          // non-zero refcount stays alive until an explicit GC safe point

    emitter.label("__rt_decref_array_free");
    super::deferred_free::emit_release_or_defer(emitter, "__rt_array_free_deep");
    emitter.label("__rt_decref_array_skip");
    emitter.instruction("ret");                                                 // return to the caller after the optional x86_64 array refcount update
}
