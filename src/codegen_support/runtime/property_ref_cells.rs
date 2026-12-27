//! Purpose:
//! Emits the managed reference cells that carry a typed property's reference guard, and the
//! routine that submits every write through such a reference to the declared type.
//!
//! Called from:
//! - `crate::codegen_support::runtime::reference_cells::emit_reference_cells()`.
//!
//! Key details:
//! - The cell keeps the ordinary two-word payload layout, so callees read and write it with
//!   the parameter's native representation; the guard record pointer lives after those words.
//! - A header flag distinguishes typed-property cells from ordinary local and variadic cells.
//! - A guard record is static data built by the user program (`reference_guard_records`): the
//!   refusal descriptor followed by the weak and the strict helper of the declared type. This
//!   module knows no PHP type: the helper accepts, converts or throws php's `TypeError`.
//! - The guard runs before the store, so a rejected write never reaches the property's value.
//! - A typed static slot has no managed header: its record is found by address in the table
//!   `_typed_static_guards` names, whose entries keep the record at the same offset as a cell.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::codegen_support::sentinels::{x86_64_heap_kind_word, REFERENCE_CELL_HEAP_KIND};

/// Header flag distinguishing a typed-property reference cell from an ordinary owned cell.
///
/// The bit sits above the payload tag and the collector pin, so every existing cell kind and
/// ownership dispatcher keeps reading the same low bytes. Only this module and the store guard
/// inspect it.
pub(crate) const PROPERTY_REFERENCE_CELL_FLAG: i64 = 1 << 19;

/// Byte size of a typed-property reference cell: two payload words, the guard record, a spare.
const PROPERTY_REFERENCE_CELL_BYTES: i64 = 32;
/// Offset of the guard record pointer in a typed-property cell and in a typed-static entry.
pub(crate) const PROPERTY_REFERENCE_RECORD: usize = 16;
/// Byte stride of one typed-static guard entry: slot address, a spare word, guard record.
pub(crate) const TYPED_STATIC_GUARD_BYTES: usize = 24;
/// Offset of the weak-mode helper in a guard record, after the four-word refusal descriptor.
const RECORD_WEAK_HELPER: usize = 32;
/// Offset of the `strict_types=1` helper in a guard record.
const RECORD_STRICT_HELPER: usize = 40;

/// Allocates a managed cell carrying a typed-property reference guard.
///
/// Input: the payload descriptor tag and the guard record address. The cell has the ordinary two
/// payload words at offset zero, so callees keep reading and writing it with the parameter's
/// native representation. The extra words are read only by the store guard.
fn emit_property_new(emitter: &mut Emitter) {
    emitter.blank();
    emitter.label_global("__rt_property_reference_cell_new");
    match emitter.target.arch {
        Arch::AArch64 => {
            // -- preserve the descriptor and the record, then allocate the owned cell --
            emitter.instruction("sub sp, sp, #32");                             // reserve metadata and linkage slots
            emitter.instruction("stp x29, x30, [sp, #16]");                     // preserve the caller frame and return address
            emitter.instruction("add x29, sp, #16");                            // establish the allocator frame
            emitter.instruction("stp x0, x1, [sp, #0]");                        // keep the payload descriptor tag and the guard record
            abi::emit_load_int_immediate(emitter, "x0", PROPERTY_REFERENCE_CELL_BYTES); // request payload plus metadata words
            abi::emit_call_label(emitter, "__rt_heap_alloc");                   // allocate the owned cell
            // -- publish the cell header, the guard record, and the zeroed payload --
            emitter.instruction("ldp x9, x11, [sp, #0]");                       // reload the payload descriptor tag and the guard record
            emitter.instruction("lsl x9, x9, #8");                              // position the tag above the cell kind
            abi::emit_load_int_immediate(emitter, "x10", PROPERTY_REFERENCE_CELL_FLAG); // materialize the typed-property marker
            emitter.instruction("orr x9, x9, x10");                             // identify a typed-property reference cell
            emitter.instruction(&format!("mov x10, #{}", REFERENCE_CELL_HEAP_KIND)); // load the managed reference-cell heap kind
            emitter.instruction("orr x9, x9, x10");                             // preserve ordinary cell ownership dispatch
            emitter.instruction("str x9, [x0, #-8]");                           // publish the cell header
            emitter.instruction("stp xzr, xzr, [x0, #0]");                      // initialize both payload words
            emitter.instruction(&format!("stp x11, xzr, [x0, #{PROPERTY_REFERENCE_RECORD}]")); // publish the guard record and clear the spare word
            // -- restore the allocator frame --
            emitter.instruction("ldp x29, x30, [sp, #16]");                     // restore the caller frame and return address
            emitter.instruction("add sp, sp, #32");                             // release the allocator frame
            abi::emit_return(emitter);
        }
        Arch::X86_64 => {
            // -- preserve the descriptor and the record, then allocate the owned cell --
            emitter.instruction("push rbp");                                    // preserve the caller frame pointer
            emitter.instruction("mov rbp, rsp");                                // establish the allocator frame
            emitter.instruction("sub rsp, 16");                                 // reserve metadata slots
            emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                // keep the payload descriptor tag
            emitter.instruction("mov QWORD PTR [rbp - 16], rsi");               // keep the guard record
            abi::emit_load_int_immediate(emitter, "rax", PROPERTY_REFERENCE_CELL_BYTES); // request payload plus metadata words
            abi::emit_call_label(emitter, "__rt_heap_alloc");                   // allocate the owned cell
            // -- publish the cell header, the guard record, and the zeroed payload --
            emitter.instruction("mov r10, QWORD PTR [rbp - 8]");                // reload the payload descriptor tag
            emitter.instruction("shl r10, 8");                                  // position the tag above the cell kind
            abi::emit_load_int_immediate(emitter, "r11", PROPERTY_REFERENCE_CELL_FLAG); // materialize the typed-property marker
            emitter.instruction("or r10, r11");                                 // identify a typed-property reference cell
            emitter.instruction(&format!("mov r11, 0x{:x}", x86_64_heap_kind_word(REFERENCE_CELL_HEAP_KIND))); // load the managed reference-cell heap kind word
            emitter.instruction("or r10, r11");                                 // preserve ordinary cell ownership dispatch
            emitter.instruction("mov QWORD PTR [rax - 8], r10");                // publish the cell header
            emitter.instruction("mov r10, QWORD PTR [rbp - 16]");               // reload the guard record
            emitter.instruction(&format!("mov QWORD PTR [rax + {PROPERTY_REFERENCE_RECORD}], r10")); // publish the guard record
            emitter.instruction(&format!("mov QWORD PTR [rax + {}], 0", PROPERTY_REFERENCE_RECORD + 8)); // clear the spare word
            emitter.instruction("mov QWORD PTR [rax], 0");                      // initialize the low payload word
            emitter.instruction("mov QWORD PTR [rax + 8], 0");                  // initialize the high payload word
            // -- restore the allocator frame --
            emitter.instruction("mov rsp, rbp");                                // release the allocator frame
            emitter.instruction("pop rbp");                                     // restore the caller frame pointer
            abi::emit_return(emitter);
        }
    }
}

/// Submits a write through a reference to the declared type of the property holding it.
///
/// Input: the reference target address (a managed cell, a static slot, or any unmanaged stack or
/// element address) and the boxed source value, whose owner the caller hands over. Output in the
/// integer result register: the owned box to store, which is the source itself when it is taken
/// as it stands (every untyped target answers that after a bounds test and two header tests) or
/// the box holding the value php converts the source to, the source then being released. A
/// refused value throws php's `TypeError` and never returns, so the property keeps its value.
fn emit_property_store_guard(emitter: &mut Emitter) {
    emitter.blank();
    emitter.label_global("__rt_reference_store_admit");
    match emitter.target.arch {
        Arch::AArch64 => emit_property_store_guard_aarch64(emitter),
        Arch::X86_64 => emit_property_store_guard_x86_64(emitter),
    }
}

/// Emits the reference store guard for AArch64.
fn emit_property_store_guard_aarch64(emitter: &mut Emitter) {
    // -- weak entry: php's coercive typing mode --
    emitter.instruction(&format!("mov x2, #{RECORD_WEAK_HELPER}"));             // select the declared type's weak helper
    emitter.instruction("b __rt_reference_store_admit_body");                   // share the guard body with the strict entry
    // -- strict entry: the assignment site declares strict_types=1 --
    emitter.label_global("__rt_reference_store_admit_strict");
    emitter.instruction(&format!("mov x2, #{RECORD_STRICT_HELPER}"));           // select the declared type's strict helper
    emitter.instruction("b __rt_reference_store_admit_body");                   // share the guard body with the weak entry
    // The body is its own global atom: a local label would be dead-stripped away from the entries.
    emitter.label_global("__rt_reference_store_admit_body");
    // -- an address that is no typed-property cell leaves here without a frame --
    abi::emit_symbol_address(emitter, "x11", "_heap_buf");
    emitter.instruction("sub x12, x0, x11");                                    // derive the target's offset into the managed heap
    emitter.instruction("cmp x12, #16");                                        // exclude addresses below the first managed payload
    emitter.instruction("b.lo __rt_reference_store_admit_unmanaged");           // stack and global addresses carry no managed property guard
    abi::emit_load_symbol_to_reg(emitter, "x11", "_heap_off", 0);
    emitter.instruction("cmp x12, x11");                                        // bound the offset by the allocator's current extent
    emitter.instruction("b.hs __rt_reference_store_admit_unmanaged");           // beyond the arena is not a managed cell
    emitter.instruction("ldur x10, [x0, #-8]");                                 // read the word a managed cell keeps its header in
    emitter.instruction("and x11, x10, #0xff");                                 // isolate the allocation kind
    emitter.instruction(&format!("cmp x11, #{REFERENCE_CELL_HEAP_KIND}"));      // is it a reference cell?
    emitter.instruction("b.ne __rt_reference_store_admit_source");              // other allocations have no typed-property metadata
    emitter.instruction("tbnz x10, #19, __rt_reference_store_admit_judge");     // only typed-property cells carry a guard record
    emitter.label("__rt_reference_store_admit_source");
    emitter.instruction("mov x0, x1");                                          // the source is stored as it stands
    abi::emit_return(emitter);
    // -- find the typed-static entry whose slot address is the reference target --
    emitter.label("__rt_reference_store_admit_unmanaged");
    abi::emit_symbol_address(emitter, "x10", "_typed_static_guards");           // locate the registered guard table header
    emitter.instruction("ldp x12, x11, [x10]");                                 // load the first entry address and the number of entries
    emitter.instruction("cbz x11, __rt_reference_store_admit_source");          // no registered static guards in this program
    emitter.label("__rt_reference_store_admit_static_loop");
    emitter.instruction("ldr x13, [x12]");                                      // load the entry's slot address
    emitter.instruction("cmp x13, x0");                                         // is this the aliased static slot?
    emitter.instruction("b.eq __rt_reference_store_admit_static");              // its record sits where a typed cell keeps its own
    emitter.instruction(&format!("add x12, x12, #{TYPED_STATIC_GUARD_BYTES}")); // advance to the next entry
    emitter.instruction("subs x11, x11, #1");                                   // count the entry off
    emitter.instruction("b.ne __rt_reference_store_admit_static_loop");         // keep scanning
    emitter.instruction("b __rt_reference_store_admit_source");                 // an unregistered address carries no guard
    // -- let the declared type's helper accept, convert or refuse the source --
    emitter.label("__rt_reference_store_admit_judge");
    emitter.instruction("sub sp, sp, #32");                                     // reserve source, selector and linkage slots
    emitter.instruction("stp x29, x30, [sp, #16]");                             // preserve the caller frame and return address
    emitter.instruction("add x29, sp, #16");                                    // establish the guard frame
    emitter.instruction("stp x1, x2, [sp, #0]");                                // keep the boxed source and the helper selector
    abi::emit_call_label(emitter, "__rt_gc_candidate_live");                    // an element or slot address may only look like a cell
    emitter.instruction("cbz x0, __rt_reference_store_admit_accept");           // no live allocation starts here
    emitter.instruction("b __rt_reference_store_admit_record");                 // the cell carries its own record
    emitter.label("__rt_reference_store_admit_static");
    emitter.instruction("sub sp, sp, #32");                                     // reserve source, selector and linkage slots
    emitter.instruction("stp x29, x30, [sp, #16]");                             // preserve the caller frame and return address
    emitter.instruction("add x29, sp, #16");                                    // establish the guard frame
    emitter.instruction("stp x1, x2, [sp, #0]");                                // keep the boxed source and the helper selector
    emitter.instruction("mov x0, x12");                                         // the entry carries the static slot's record
    emitter.label("__rt_reference_store_admit_record");
    emitter.instruction(&format!("ldr x11, [x0, #{PROPERTY_REFERENCE_RECORD}]")); // load the declared type's guard record
    emitter.instruction("cbz x11, __rt_reference_store_admit_accept");          // a target without a record accepts every value
    // -- a refusal, or a throwing diagnostic handler, unwinds from the helper: release the source --
    emitter.instruction("mov x0, x11");                                         // keep the record out of the link's scratch registers
    emitter.instruction("sub x9, x29, #16");                                    // address the slot owning the boxed source
    abi::emit_push_call_operand_owner(emitter, "x9", false);
    emitter.instruction("mov x1, x0");                                          // pass the refusal descriptor that opens the record
    emitter.instruction("ldp x0, x10, [x29, #-16]");                            // pass the boxed source and reload the selector
    emitter.instruction("ldr x11, [x1, x10]");                                  // load the selected helper
    emitter.instruction("blr x11");                                             // judge the source; a refusal throws from here
    emitter.instruction("cmp x9, #0");                                          // did the helper build a converted value?
    emitter.instruction("csel x0, xzr, x0, eq");                                // no converted value: the source is stored as it stands
    emitter.instruction("str x0, [x29, #-8]");                                  // keep the converted box while the record is detached
    abi::emit_pop_call_operand_owner(emitter);
    emitter.instruction("ldp x0, x9, [x29, #-16]");                             // reload the source and the converted box
    emitter.instruction("cbz x9, __rt_reference_store_admit_accept");           // the source is stored as it stands
    // -- the converted value replaces the source, which is released --
    emitter.instruction("str x9, [x29, #-16]");                                 // keep the converted value's box
    abi::emit_call_label(emitter, "__rt_decref_mixed");
    emitter.label("__rt_reference_store_admit_accept");
    emitter.instruction("ldr x0, [sp, #0]");                                    // return the box to store
    emitter.instruction("ldp x29, x30, [sp, #16]");                             // restore the caller frame and return address
    emitter.instruction("add sp, sp, #32");                                     // release the guard frame
    abi::emit_return(emitter);
}

/// Emits the reference store guard for x86_64.
fn emit_property_store_guard_x86_64(emitter: &mut Emitter) {
    // -- weak entry: php's coercive typing mode --
    emitter.instruction(&format!("mov edx, {RECORD_WEAK_HELPER}"));             // select the declared type's weak helper
    emitter.instruction("jmp __rt_reference_store_admit_body");                 // share the guard body with the strict entry
    // -- strict entry: the assignment site declares strict_types=1 --
    emitter.label_global("__rt_reference_store_admit_strict");
    emitter.instruction(&format!("mov edx, {RECORD_STRICT_HELPER}"));           // select the declared type's strict helper
    emitter.instruction("jmp __rt_reference_store_admit_body");                 // share the guard body with the weak entry
    // The body is its own global atom: a local label would be dead-stripped away from the entries.
    emitter.label_global("__rt_reference_store_admit_body");
    // -- an address that is no typed-property cell leaves here without a frame --
    abi::emit_symbol_address(emitter, "r10", "_heap_buf");
    emitter.instruction("mov r9, rdi");                                         // keep the target address for the header tests
    emitter.instruction("sub r9, r10");                                         // derive the target's offset into the managed heap
    emitter.instruction("cmp r9, 16");                                          // exclude addresses below the first managed payload
    emitter.instruction("jb __rt_reference_store_admit_unmanaged");             // stack and global addresses carry no managed property guard
    abi::emit_load_symbol_to_reg(emitter, "r10", "_heap_off", 0);
    emitter.instruction("cmp r9, r10");                                         // bound the offset by the allocator's current extent
    emitter.instruction("jae __rt_reference_store_admit_unmanaged");            // beyond the arena is not a managed cell
    emitter.instruction(&format!("cmp BYTE PTR [rdi - 8], {REFERENCE_CELL_HEAP_KIND}")); // is it a reference cell?
    emitter.instruction("jne __rt_reference_store_admit_source");               // other allocations have no typed-property metadata
    emitter.instruction(&format!("test DWORD PTR [rdi - 8], {PROPERTY_REFERENCE_CELL_FLAG}")); // does the cell carry the typed-property marker?
    emitter.instruction("jne __rt_reference_store_admit_judge");                // only typed-property cells carry a guard record
    emitter.label("__rt_reference_store_admit_source");
    emitter.instruction("mov rax, rsi");                                        // the source is stored as it stands
    abi::emit_return(emitter);
    // -- find the typed-static entry whose slot address is the reference target --
    emitter.label("__rt_reference_store_admit_unmanaged");
    abi::emit_symbol_address(emitter, "r10", "_typed_static_guards");           // locate the registered guard table header
    emitter.instruction("mov r9, QWORD PTR [r10 + 8]");                         // load the number of registered entries
    emitter.instruction("mov rax, QWORD PTR [r10]");                            // load the first entry address
    emitter.instruction("test r9, r9");                                         // does this program register static guards?
    emitter.instruction("je __rt_reference_store_admit_source");                // no registered static guards in this program
    emitter.label("__rt_reference_store_admit_static_loop");
    emitter.instruction("cmp QWORD PTR [rax], rdi");                            // is this the aliased static slot?
    emitter.instruction("je __rt_reference_store_admit_static");                // its record sits where a typed cell keeps its own
    emitter.instruction(&format!("add rax, {TYPED_STATIC_GUARD_BYTES}"));       // advance to the next entry
    emitter.instruction("sub r9, 1");                                           // count the entry off
    emitter.instruction("jne __rt_reference_store_admit_static_loop");          // keep scanning
    emitter.instruction("jmp __rt_reference_store_admit_source");               // an unregistered address carries no guard
    // -- let the declared type's helper accept, convert or refuse the source --
    emitter.label("__rt_reference_store_admit_judge");
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the guard frame
    emitter.instruction("sub rsp, 16");                                         // reserve source and selector slots
    emitter.instruction("mov QWORD PTR [rbp - 8], rsi");                        // keep the boxed source
    emitter.instruction("mov QWORD PTR [rbp - 16], rdx");                       // keep the helper selector
    emitter.instruction("mov rax, rdi");                                        // validate the candidate cell address
    abi::emit_call_label(emitter, "__rt_gc_candidate_live");                    // an element or slot address may only look like a cell
    emitter.instruction("test rax, rax");                                       // did the address name a live allocation?
    emitter.instruction("je __rt_reference_store_admit_accept");                // no live allocation starts here
    emitter.instruction("jmp __rt_reference_store_admit_record");               // the cell carries its own record
    emitter.label("__rt_reference_store_admit_static");
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the guard frame
    emitter.instruction("sub rsp, 16");                                         // reserve source and selector slots
    emitter.instruction("mov QWORD PTR [rbp - 8], rsi");                        // keep the boxed source
    emitter.instruction("mov QWORD PTR [rbp - 16], rdx");                       // keep the helper selector
    emitter.label("__rt_reference_store_admit_record");
    emitter.instruction(&format!("mov rsi, QWORD PTR [rax + {PROPERTY_REFERENCE_RECORD}]")); // pass the refusal descriptor that opens the record
    emitter.instruction("test rsi, rsi");                                       // does the target name a declared type?
    emitter.instruction("je __rt_reference_store_admit_accept");                // a target without a record accepts every value
    // -- a refusal, or a throwing diagnostic handler, unwinds from the helper: release the source --
    emitter.instruction("lea r11, [rbp - 8]");                                  // address the slot owning the boxed source
    abi::emit_push_call_operand_owner(emitter, "r11", false);
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // pass the boxed source
    emitter.instruction("mov rax, rdi");                                        // the unbox helpers read the box from the result register
    emitter.instruction("mov r10, QWORD PTR [rbp - 16]");                       // reload the helper selector
    emitter.instruction("call QWORD PTR [rsi + r10]");                          // judge the source; a refusal throws from here
    emitter.instruction("xor r10d, r10d");                                      // prepare the answer of a source stored as it stands
    emitter.instruction("test r11, r11");                                       // did the helper build a converted value?
    emitter.instruction("cmovz rax, r10");                                      // no converted value to keep
    emitter.instruction("mov QWORD PTR [rbp - 16], rax");                       // keep the converted box while the record is detached
    abi::emit_pop_call_operand_owner(emitter);
    emitter.instruction("mov r11, QWORD PTR [rbp - 16]");                       // reload the converted box
    emitter.instruction("test r11, r11");                                       // did the helper build one?
    emitter.instruction("je __rt_reference_store_admit_accept");                // the source is stored as it stands
    // -- the converted value replaces the source, which is released --
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // release the source the store owned
    emitter.instruction("mov QWORD PTR [rbp - 8], r11");                        // keep the converted value's box
    abi::emit_call_label(emitter, "__rt_decref_mixed");
    emitter.label("__rt_reference_store_admit_accept");
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // return the box to store
    emitter.instruction("mov rsp, rbp");                                        // release the guard frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    abi::emit_return(emitter);
}

/// Emits the typed-property reference allocator and the reference store guard.
pub(super) fn emit(emitter: &mut Emitter) {
    emit_property_new(emitter);
    emit_property_store_guard(emitter);
}
