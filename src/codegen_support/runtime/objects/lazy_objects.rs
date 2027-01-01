//! Purpose:
//! Emits the runtime half of php 8.4 lazy objects: the header test every property access makes,
//! the call into the compiled initializer, and the slot primitives that initializer is built on.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::managed`, which emits the routines once.
//! - `crate::codegen::lower_inst::objects::lazy_gate` (property accesses) and the object walkers
//!   (`serialize`, JSON, `==`, `clone`, foreach), which call `__rt_lazy_touch`.
//! - `crate::codegen::lower_inst::builtins::lazy_objects`, which calls `__rt_lazy_op` and
//!   `__rt_lazy_key` for `crate::lazy_object_prelude`.
//!
//! Key details:
//! - STATE. Bit 13 of the heap kind word marks an uninitialized lazy object, beside bit 14, the
//!   "destructor done" bit: both live in the low 16 bits, the only ones the AArch64 collector
//!   keeps. A lazy object also carries bit 14, because php never destructs an uninitialized one.
//! - Every slot of a lazy object that initialization would fill holds the uninitialized marker
//!   and owns nothing. Only code that never touches the object as php defines it (`(array)`,
//!   `var_dump`, `print_r`) may read such a slot, and it already skips the marker.
//! - `__rt_lazy_touch` returns with every argument and result register intact, so a walker can call
//!   it first thing. What php does on first use is compiled PHP, reached through
//!   `_elephc_lazy_touch_fn` (zero in a program without lazy objects). That function RETURNS a
//!   Throwable instead of throwing it, so the borrowed receiver box is released on both paths.
//! - PROXIES. A lazy proxy carries bit 12 as well, and keeps its bits once initialized: every
//!   property access then belongs to the real instance its factory returned. The compiled function
//!   answers `[real instance]`, `__rt_lazy_touch` puts that instance in the object's argument
//!   register, and leaves its box in `x9` / `r11` (zero when the access stays on the object). The
//!   prelude owns the box for as long as the proxy lives.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::codegen_support::runtime::io::VD_DESC_ROW_BYTES;

/// Bit of the heap kind word that marks an uninitialized lazy object.
const LAZY_OBJECT_BIT: u32 = 13;

/// Bit of the heap kind word that tells a lazy proxy from a lazy ghost.
pub(crate) const LAZY_PROXY_BIT: u32 = 12;

/// Byte offset of the first element of a packed array.
const FIRST_ELEMENT: usize = 24;

/// The register `__rt_lazy_touch` leaves the box of the real instance in.
pub(crate) fn lazy_real_box_reg(emitter: &Emitter) -> &'static str {
    match emitter.target.arch {
        Arch::AArch64 => "x9",
        Arch::X86_64 => "r11",
    }
}

/// How a walker touches a whole object.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WholeTouch {
    /// Initializes it.
    Initialize,
    /// Initializes it unless its options exempt serialization.
    Serialize,
    /// Only replaces an initialized proxy by its real instance.
    Resolve,
}

/// Slot primitives of `__rt_lazy_op`, in dispatch order. The prelude passes these numbers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i64)]
pub(crate) enum LazyOp {
    /// Answers 1 for an uninitialized lazy object and for a proxy, initialized or not.
    Status = 0,
    /// Answers the number of declared property slots.
    SlotCount = 1,
    /// Exchanges slot `index` between the object and its template.
    SwapSlot = 2,
    /// Releases slot `index` and leaves the uninitialized marker in it.
    BlankSlot = 3,
    /// Exchanges the dynamic-property tables of the object and its template.
    SwapDynamic = 4,
    /// Releases the dynamic-property table.
    DropDynamic = 5,
    /// Marks the object lazy, destructor suppressed.
    Mark = 6,
    /// Clears both marks.
    Unmark = 7,
    /// Gives the object's handle back and suppresses its destructor: a template is invisible.
    Hide = 8,
    /// Answers the number of rows `__rt_lazy_key` indexes.
    RowCount = 9,
    /// Answers the slot index of row `index`.
    RowSlot = 10,
    /// Runs the destructor, as php does before it makes an existing object lazy.
    Destruct = 11,
    /// Marks the object as a lazy proxy, destructor suppressed.
    MarkProxy = 12,
    /// Answers and clears the kind of access that touches the object, a [`LazyAccess`].
    AccessKind = 13,
    /// Answers 1 when slot `index` belongs to a property with a declared type.
    SlotIsTyped = 14,
    /// Takes the calling function out of the backtraces.
    HideFrame = 15,
}

/// What a property instruction does to the property it touches a lazy object for, when php would
/// first offer an undeclared name to a magic method; zero for every other touch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i64)]
pub(crate) enum LazyAccess {
    Read = 1,
    Write = 2,
    Isset = 3,
    Unset = 4,
}

/// Branches to `ready` unless the live object in `object` is an uninitialized lazy one.
pub(crate) fn emit_branch_unless_lazy(emitter: &mut Emitter, object: &str, ready: &str) {
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction(&format!("ldur x9, [{object}, #-8]"));          // read the heap kind word
            emitter.instruction(&format!("tbz x9, #{LAZY_OBJECT_BIT}, {ready}")); // an ordinary object needs nothing
        }
        Arch::X86_64 => {
            emitter.instruction(&format!("test QWORD PTR [{object} - 8], {:#x}", 1u32 << LAZY_OBJECT_BIT)); // is it an uninitialized lazy object?
            emitter.instruction(&format!("jz {ready}"));                        // an ordinary object needs nothing
        }
    }
}

/// Initializes the object in the first argument register at the ENTRY of a walker, before the
/// walker has a frame. `serialization` lets the object's options decide; every other argument
/// survives, and the object becomes the real instance of a proxy.
pub(crate) fn emit_lazy_touch(emitter: &mut Emitter, label_prefix: &str, serialization: bool) {
    let object = abi::int_arg_reg_name(emitter.target, 0);
    let touch = if serialization { WholeTouch::Serialize } else { WholeTouch::Initialize };
    emit_whole_touch(emitter, label_prefix, object, touch, true);
}

/// Replaces an initialized proxy in the first argument register by its real instance, at the entry
/// of a walker that shows an uninitialized object as it is.
pub(crate) fn emit_lazy_resolve(emitter: &mut Emitter, label_prefix: &str) {
    let object = abi::int_arg_reg_name(emitter.target, 0);
    emit_whole_touch(emitter, label_prefix, object, WholeTouch::Resolve, true);
}

/// [`emit_lazy_resolve`] for a walker whose object is in the integer result register.
pub(crate) fn emit_lazy_resolve_result(emitter: &mut Emitter, label_prefix: &str) {
    let object = abi::int_result_reg(emitter);
    emit_whole_touch(emitter, label_prefix, object, WholeTouch::Resolve, true);
}

/// [`emit_lazy_resolve`] from inside an established, aligned frame.
pub(crate) fn emit_lazy_resolve_in_frame(emitter: &mut Emitter, label_prefix: &str) {
    let object = abi::int_arg_reg_name(emitter.target, 0);
    emit_whole_touch(emitter, label_prefix, object, WholeTouch::Resolve, false);
}

/// [`emit_lazy_touch`] for a walker whose object is in the integer result register.
pub(crate) fn emit_lazy_touch_result(emitter: &mut Emitter, label_prefix: &str) {
    let object = abi::int_result_reg(emitter);
    emit_whole_touch(emitter, label_prefix, object, WholeTouch::Initialize, true);
}

/// [`emit_lazy_touch`] from inside an established, aligned frame.
pub(crate) fn emit_lazy_touch_in_frame(emitter: &mut Emitter, label_prefix: &str) {
    let object = abi::int_arg_reg_name(emitter.target, 0);
    emit_whole_touch(emitter, label_prefix, object, WholeTouch::Initialize, false);
}

/// Emits the test and the call shared by the whole-object touches.
fn emit_whole_touch(
    emitter: &mut Emitter,
    label_prefix: &str,
    object: &str,
    touch: WholeTouch,
    at_entry: bool,
) {
    let ready = format!("{label_prefix}_not_lazy");
    let entry = match touch {
        WholeTouch::Initialize => "__rt_lazy_touch_all",
        WholeTouch::Serialize => "__rt_lazy_touch_serialize",
        WholeTouch::Resolve => "__rt_lazy_touch_resolve",
    };
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction(&format!("cbz {object}, {ready}"));             // no object, nothing to initialize
        }
        Arch::X86_64 => {
            emitter.instruction(&format!("test {object}, {object}"));           // no object?
            emitter.instruction(&format!("jz {ready}"));                        // nothing to initialize
        }
    }
    emit_branch_unless_lazy(emitter, object, &ready);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("stp x29, x30, [sp, #-16]!");                   // preserve the walker's return address
            emitter.instruction(&format!("bl {entry}"));                        // run the initializer, preserving the arguments
            emitter.instruction("ldp x29, x30, [sp], #16");                     // restore the walker's return address
        }
        Arch::X86_64 => {
            if object != "rdi" {
                emitter.instruction(&format!("mov rdi, {object}"));             // pass the walker's object
            }
            if at_entry {
                emitter.instruction("push rbp");                                // align the nested call at the walker's entry
            }
            emitter.instruction(&format!("call {entry}"));                      // run the initializer, preserving the arguments
            if at_entry {
                emitter.instruction("pop rbp");                                 // restore the walker's caller frame pointer
            }
            if object != "rdi" {
                emitter.instruction(&format!("mov {object}, rdi"));             // the real instance of a proxy, or the same object
            }
        }
    }
    emitter.label(&ready);
}

/// Emits the entries of `__rt_lazy_touch` for an access to the whole object: `_all` always
/// initializes, `_serialize` lets the object's options decide, `_resolve` never initializes. All
/// preserve every argument but the object, which a proxy's real instance replaces.
fn emit_touch_whole(emitter: &mut Emitter) {
    for (entry, name) in [
        ("__rt_lazy_touch_all", None),
        ("__rt_lazy_touch_serialize", Some(("_lazy_serialize_access", crate::lazy_object_prelude::SERIALIZE_ACCESS))),
        ("__rt_lazy_touch_resolve", Some(("_lazy_resolve_access", crate::lazy_object_prelude::RESOLVE_ACCESS))),
    ] {
        emitter.blank();
        emitter.label_global(entry);
        match emitter.target.arch {
            Arch::AArch64 => {
                emitter.instruction("stp x29, x30, [sp, #-32]!");               // preserve the frame linkage
                emitter.instruction("mov x29, sp");                             // establish the helper frame
                emitter.instruction("stp x1, x2, [sp, #16]");                   // preserve the walker's arguments the name replaces
                emitter.instruction("mov x1, #0");                              // no name
                emitter.instruction("mov x2, #0");                              // the empty access always initializes
                if let Some((symbol, access)) = name {
                    abi::emit_symbol_address(emitter, "x1", symbol);
                    emitter.instruction(&format!("mov x2, #{}", access.len())); // a reserved access, which no property has
                }
                emitter.instruction("bl __rt_lazy_touch");                      // initialize the object
                emitter.instruction("ldp x1, x2, [sp, #16]");                   // restore the walker's arguments
                emitter.instruction("ldp x29, x30, [sp], #32");                 // restore the frame linkage
            }
            Arch::X86_64 => {
                emitter.instruction("push rbp");                                // preserve the caller frame pointer
                emitter.instruction("mov rbp, rsp");                            // establish the helper frame
                emitter.instruction("push rsi");                                // preserve the walker's second argument
                emitter.instruction("push rdx");                                // preserve the walker's third argument
                emitter.instruction("xor esi, esi");                            // no name
                emitter.instruction("xor edx, edx");                            // the empty access always initializes
                if let Some((symbol, access)) = name {
                    abi::emit_symbol_address(emitter, "rsi", symbol);
                    emitter.instruction(&format!("mov edx, {}", access.len())); // a reserved access, which no property has
                }
                emitter.instruction("call __rt_lazy_touch");                    // initialize the object
                emitter.instruction("pop rdx");                                 // restore the walker's third argument
                emitter.instruction("pop rsi");                                 // restore the walker's second argument
                emitter.instruction("pop rbp");                                 // restore the caller frame pointer
            }
        }
        emitter.instruction("ret");                                             // the walker can visit the object
    }
}

/// Emits `__rt_lazy_boxed_object`: the uninitialized lazy object inside the box in the result
/// register, or zero for anything else.
fn emit_boxed_object(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: lazy_boxed_object ---");
    emitter.label_global("__rt_lazy_boxed_object");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("stp x29, x30, [sp, #-16]!");                   // preserve the frame linkage
            emitter.instruction("mov x29, sp");                                 // establish the helper frame
            emitter.instruction("bl __rt_mixed_unbox_lenient");                 // expose the value's tag and payload
            emitter.instruction("ldp x29, x30, [sp], #16");                     // restore the frame linkage
            emitter.instruction("cmp x0, #6");                                  // an object?
            emitter.instruction("mov x0, x1");                                  // the object, if it is one
            emitter.instruction("b.ne __rt_lazy_boxed_object_none");            // anything else has no properties
            emit_branch_unless_lazy(emitter, "x0", "__rt_lazy_boxed_object_none");
            emitter.instruction("ret");                                         // answer the lazy object
            emitter.label("__rt_lazy_boxed_object_none");
            emitter.instruction("mov x0, #0");                                  // nothing to initialize
        }
        Arch::X86_64 => {
            emitter.instruction("push rbp");                                    // align the nested call
            emitter.instruction("call __rt_mixed_unbox_lenient");               // expose the value's tag and payload
            emitter.instruction("pop rbp");                                     // restore the caller frame pointer
            emitter.instruction("cmp rax, 6");                                  // an object?
            emitter.instruction("jne __rt_lazy_boxed_object_none");             // anything else has no properties
            emitter.instruction("mov rax, rdi");                                // the object
            emit_branch_unless_lazy(emitter, "rax", "__rt_lazy_boxed_object_none");
            emitter.instruction("ret");                                         // answer the lazy object
            emitter.label("__rt_lazy_boxed_object_none");
            emitter.instruction("xor eax, eax");                                // nothing to initialize
        }
    }
    emitter.instruction("ret");                                                 // return to the property access
}

/// Emits every lazy-object routine for the active target.
pub(crate) fn emit_lazy_objects(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => {
            emit_touch_aarch64(emitter);
            emit_forget_aarch64(emitter);
            emit_op_aarch64(emitter);
            emit_key_aarch64(emitter);
        }
        Arch::X86_64 => {
            emit_touch_x86_64(emitter);
            emit_forget_x86_64(emitter);
            emit_op_x86_64(emitter);
            emit_key_x86_64(emitter);
        }
    }
    emit_ask(emitter);
    emit_dump_view(emitter);
    emit_wrap_clone(emitter);
    emit_touch_whole(emitter);
    emit_boxed_object(emitter);
}

/// Boxes the object in frame slot `object` and keeps the owned box in slot `boxed`.
fn emit_box_slot(emitter: &mut Emitter, object: usize, boxed: usize) {
    let (tag, low, high) = match emitter.target.arch {
        Arch::AArch64 => ("x0", "x1", "x2"),
        Arch::X86_64 => ("rax", "rdi", "rsi"),
    };
    abi::load_at_offset(emitter, low, object);
    abi::emit_load_int_immediate(emitter, tag, 6);
    abi::emit_load_int_immediate(emitter, high, 0);
    abi::emit_call_label(emitter, "__rt_mixed_from_value");
    abi::store_at_offset(emitter, tag, boxed);
}

/// Calls the compiled function whose address the data word `word` holds.
fn emit_call_word(emitter: &mut Emitter, word: &str) {
    let entry = abi::symbol_scratch_reg(emitter);
    abi::emit_load_symbol_to_reg(emitter, entry, word, 0);
    abi::emit_call_reg(emitter, entry);
}

/// Emits `__rt_lazy_ask(object, name, length)`: the boxed answer of the compiled
/// [`crate::lazy_object_prelude::TOUCH`], owned by the caller.
fn emit_ask(emitter: &mut Emitter) {
    const FRAME: usize = 64;
    let result = abi::int_result_reg(emitter);
    let args: Vec<_> = (0..3).map(|index| abi::int_arg_reg_name(emitter.target, index)).collect();
    emitter.blank();
    emitter.comment("--- runtime: lazy_ask ---");
    emitter.label_global("__rt_lazy_ask");
    abi::emit_frame_prologue(emitter, FRAME);
    for (index, register) in args.iter().enumerate() {
        abi::store_at_offset(emitter, register, 8 * (index + 1));
    }
    emit_box_slot(emitter, 8, 32);
    abi::emit_reg_move(emitter, args[0], result);
    abi::load_at_offset(emitter, args[1], 16);
    abi::load_at_offset(emitter, args[2], 24);
    emit_call_word(emitter, "_elephc_lazy_touch_fn");
    abi::store_at_offset(emitter, result, 40);
    abi::load_at_offset(emitter, result, 32);
    abi::emit_call_label(emitter, "__rt_decref_mixed");
    abi::load_at_offset(emitter, result, 40);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}

/// Emits `__rt_lazy_dump_view(object)`: the boxed `['instance' => real instance]` a dump shows for
/// an initialized proxy, owned by the caller, or zero for a lazy object shown as it is.
fn emit_dump_view(emitter: &mut Emitter) {
    const FRAME: usize = 32;
    let result = abi::int_result_reg(emitter);
    emitter.blank();
    emitter.comment("--- runtime: lazy_dump_view ---");
    emitter.label_global("__rt_lazy_dump_view");
    abi::emit_frame_prologue(emitter, FRAME);
    let (name, length) =
        (abi::int_arg_reg_name(emitter.target, 1), abi::int_arg_reg_name(emitter.target, 2));
    abi::emit_symbol_address(emitter, name, "_lazy_dump_access");
    abi::emit_load_int_immediate(emitter, length, crate::lazy_object_prelude::DUMP_ACCESS.len() as i64);
    abi::emit_call_label(emitter, "__rt_lazy_ask");
    abi::store_at_offset(emitter, result, 8);
    abi::emit_call_label(emitter, "__rt_mixed_unbox");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("sub x0, x0, #5");                              // zero when there is an array to show
        }
        Arch::X86_64 => {
            emitter.instruction("sub rax, 5");                                  // zero when there is an array to show
        }
    }
    abi::emit_branch_if_int_result_zero(emitter, "__rt_lazy_dump_view_found");
    abi::load_at_offset(emitter, result, 8);
    abi::emit_call_label(emitter, "__rt_decref_mixed");
    abi::emit_load_int_immediate(emitter, result, 0);
    abi::emit_jump(emitter, "__rt_lazy_dump_view_done");
    emitter.label("__rt_lazy_dump_view_found");
    abi::load_at_offset(emitter, result, 8);
    emitter.label("__rt_lazy_dump_view_done");
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}

/// Emits `__rt_lazy_wrap_clone(proxy, clone)`: a new proxy whose real instance is `clone`, the
/// clone of the first one's. It consumes the caller's reference to `clone` and answers an owned
/// object.
fn emit_wrap_clone(emitter: &mut Emitter) {
    const FRAME: usize = 64;
    let result = abi::int_result_reg(emitter);
    let (first, second) =
        (abi::int_arg_reg_name(emitter.target, 0), abi::int_arg_reg_name(emitter.target, 1));
    let payload = match emitter.target.arch {
        Arch::AArch64 => "x1",
        Arch::X86_64 => "rdi",
    };
    emitter.blank();
    emitter.comment("--- runtime: lazy_wrap_clone ---");
    emitter.label_global("__rt_lazy_wrap_clone");
    abi::emit_frame_prologue(emitter, FRAME);
    abi::store_at_offset(emitter, first, 8);
    abi::store_at_offset(emitter, second, 16);
    emit_box_slot(emitter, 8, 24);
    emit_box_slot(emitter, 16, 32);
    abi::load_at_offset(emitter, first, 24);
    abi::load_at_offset(emitter, second, 32);
    emit_call_word(emitter, "_elephc_lazy_wrap_fn");
    abi::store_at_offset(emitter, result, 40);
    for boxed in [24, 32] {
        abi::load_at_offset(emitter, result, boxed);
        abi::emit_call_label(emitter, "__rt_decref_mixed");
    }
    abi::load_at_offset(emitter, result, 16);
    abi::emit_call_label(emitter, "__rt_decref_any");
    abi::load_at_offset(emitter, result, 40);
    abi::emit_call_label(emitter, "__rt_mixed_unbox");
    abi::store_at_offset(emitter, payload, 48);
    abi::load_at_offset(emitter, result, 48);
    abi::emit_call_label(emitter, "__rt_incref");
    abi::load_at_offset(emitter, result, 40);
    abi::emit_call_label(emitter, "__rt_decref_mixed");
    abi::load_at_offset(emitter, result, 48);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}

/// Saves (or restores) the source site a diagnostic of the interrupted access names, which the user
/// code of an initializer moves. `slot` is a frame offset.
fn emit_diagnostic_site(emitter: &mut Emitter, slot: usize, save: bool) {
    let scratch = abi::secondary_scratch_reg(emitter);
    let site = abi::php_site_symbol(&emitter.target);
    if save {
        abi::emit_load_symbol_to_reg(emitter, scratch, &site, 0);
        abi::store_at_offset(emitter, scratch, slot);
    } else {
        abi::load_at_offset(emitter, scratch, slot);
        abi::emit_store_reg_to_symbol(emitter, scratch, &site, 0);
    }
}

/// Emits `__rt_lazy_touch(x0 object, x1 name, x2 length)`; an empty name always initializes.
fn emit_touch_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: lazy_touch ---");
    emitter.label_global("__rt_lazy_touch");
    emitter.instruction("cbz x0, __rt_lazy_touch_ret");                         // no object, nothing to initialize
    emitter.instruction("ldr x9, [x0, #-8]");                                   // read the heap kind word
    emitter.instruction(&format!("tbz x9, #{LAZY_OBJECT_BIT}, __rt_lazy_touch_ret")); // an ordinary object leaves at once
    abi::emit_symbol_address(emitter, "x9", "_elephc_lazy_touch_fn");
    emitter.instruction("ldr x9, [x9]");                                        // load the compiled initializer entry
    emitter.instruction("cbz x9, __rt_lazy_touch_ret");                         // a program without lazy objects has none
    emitter.instruction("sub sp, sp, #144");                                    // reserve the register save area
    emitter.instruction("stp x29, x30, [sp, #128]");                            // preserve the frame linkage
    emitter.instruction("add x29, sp, #128");                                   // establish the helper frame
    emitter.instruction("stp x0, x1, [sp]");                                    // preserve the object and the name pointer
    emitter.instruction("stp x2, x3, [sp, #16]");                               // preserve the name length and argument four
    emitter.instruction("stp x4, x5, [sp, #32]");                               // preserve arguments five and six
    emitter.instruction("stp x6, x7, [sp, #48]");                               // preserve arguments seven and eight
    emitter.instruction("str xzr, [sp, #80]");                                  // no real instance yet
    emit_diagnostic_site(emitter, 24, true);
    emitter.instruction("ldp x0, x1, [sp]");                                    // the object and the name pointer
    emitter.instruction("ldr x2, [sp, #16]");                                   // the name length
    emitter.instruction("bl __rt_lazy_ask");                                    // initialize; answers null, the Throwable raised or [real instance]
    emitter.instruction("str x0, [sp, #72]");                                   // keep the boxed answer
    emit_diagnostic_site(emitter, 24, false);
    emitter.instruction("ldr x0, [sp, #72]");                                   // reload the boxed answer
    emitter.instruction("bl __rt_mixed_unbox");                                 // expose its tag
    emitter.instruction("cmp x0, #4");                                          // a proxy, which answers its real instance?
    emitter.instruction("b.ne __rt_lazy_touch_plain");                          // the access stays on the object
    emitter.instruction(&format!("ldr x0, [x1, #{FIRST_ELEMENT}]"));            // the box the prelude keeps for the proxy
    emitter.instruction("str x0, [sp, #80]");                                   // report it to the caller
    emitter.instruction("bl __rt_mixed_unbox");                                 // expose the real instance
    emitter.instruction("str x1, [sp]");                                        // it takes the place of the proxy
    emitter.instruction("mov x0, #4");                                          // the answer is not a Throwable
    emitter.label("__rt_lazy_touch_plain");
    emitter.instruction("cmp x0, #6");                                          // did the initializer raise?
    emitter.instruction("ldr x0, [sp, #72]");                                   // the boxed answer, owned by this frame
    emitter.instruction("b.eq __rt_lazy_touch_throw");                          // propagate the Throwable
    emitter.instruction("bl __rt_decref_mixed");                                // release the null answer
    emitter.instruction("ldp x0, x1, [sp]");                                    // restore the object and the name pointer
    emitter.instruction("ldp x2, x3, [sp, #16]");                               // restore the name length and argument four
    emitter.instruction("ldp x4, x5, [sp, #32]");                               // restore arguments five and six
    emitter.instruction("ldp x6, x7, [sp, #48]");                               // restore arguments seven and eight
    emitter.instruction("ldr x9, [sp, #80]");                                   // the box of the real instance, or zero
    emitter.instruction("ldp x29, x30, [sp, #128]");                            // restore the frame linkage
    emitter.instruction("add sp, sp, #144");                                    // release the register save area
    emitter.label("__rt_lazy_touch_ret");
    emitter.instruction("ret");                                                 // the object is usable
    emitter.label("__rt_lazy_touch_throw");
    emitter.instruction("ldp x29, x30, [sp, #128]");                            // restore the frame linkage before unwinding
    emitter.instruction("add sp, sp, #144");                                    // release the register save area
    emitter.instruction("b __rt_throw_boxed_destructor_exception");             // transfer the owned box to native throw state
}

/// Emits `__rt_lazy_forget(x0 object)`, which drops what the prelude keeps for a dying lazy object.
fn emit_forget_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: lazy_forget ---");
    emitter.label_global("__rt_lazy_forget");
    emitter.instruction("ldr x9, [x0, #-8]");                                   // read the heap kind word
    emitter.instruction(&format!("tbz x9, #{LAZY_OBJECT_BIT}, __rt_lazy_forget_ret")); // only a lazy object has an entry
    abi::emit_symbol_address(emitter, "x9", "_elephc_lazy_forget_fn");
    emitter.instruction("ldr x9, [x9]");                                        // load the compiled release entry
    emitter.instruction("cbz x9, __rt_lazy_forget_ret");                        // absent without lazy objects
    emitter.instruction("stp x29, x30, [sp, #-32]!");                           // preserve the frame linkage
    emitter.instruction("mov x29, sp");                                         // establish the helper frame
    emitter.instruction("str x9, [sp, #16]");                                   // keep the entry across the handle lookup
    emitter.instruction("bl __rt_object_handle_of");                            // the entry is keyed by the object handle
    emitter.instruction("ldr x9, [sp, #16]");                                   // reload the entry
    emitter.instruction("blr x9");                                              // drop the template and the initializer
    emitter.instruction("ldp x29, x30, [sp], #32");                             // restore the frame linkage
    emitter.label("__rt_lazy_forget_ret");
    emitter.instruction("ret");                                                 // continue the release
}

/// Emits `__rt_lazy_op(x0 object, x1 template, x2 op, x3 index) -> x0`; see [`LazyOp`].
fn emit_op_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: lazy_op ---");
    emitter.label_global("__rt_lazy_op");
    emitter.instruction("cbz x0, __rt_lazy_op_zero");                           // a non-object has no lazy state
    for (op, label) in [
        (LazyOp::Status, "status"),
        (LazyOp::Mark, "mark"),
        (LazyOp::Unmark, "unmark"),
        (LazyOp::Hide, "hide"),
        (LazyOp::RowCount, "row_count"),
        (LazyOp::RowSlot, "row_slot"),
        (LazyOp::Destruct, "destruct"),
        (LazyOp::MarkProxy, "mark_proxy"),
        (LazyOp::AccessKind, "access_kind"),
        (LazyOp::SlotIsTyped, "slot_is_typed"),
        (LazyOp::HideFrame, "hide_frame"),
    ] {
        emitter.instruction(&format!("cmp x2, #{}", op as i64));                // is it this primitive?
        emitter.instruction(&format!("b.eq __rt_lazy_op_{label}"));             // run it
    }
    // -- the layout primitives: x9 = class id, x10 = slot count, x11 = dynamic-table offset or 0 --
    emitter.instruction("ldr x9, [x0]");                                        // read the runtime class id
    abi::emit_symbol_address(emitter, "x12", "_class_gc_desc_count");
    emitter.instruction("ldr x12, [x12]");                                      // load the class table extent
    emitter.instruction("cmp x9, x12");                                         // is the class described?
    emitter.instruction("b.hs __rt_lazy_op_zero");                              // no: it has no declared slots
    abi::emit_symbol_address(emitter, "x12", "_class_object_payload_sizes");
    emitter.instruction("ldr x10, [x12, x9, lsl #3]");                          // load the payload size
    abi::emit_symbol_address(emitter, "x12", "_class_object_dynamic_prop_flags");
    emitter.instruction("ldr x13, [x12, x9, lsl #3]");                          // does the class keep a dynamic table?
    emitter.instruction("sub x10, x10, #8");                                    // the last word of the payload, or the end of the slots
    emitter.instruction("cmp x13, #0");                                         // no dynamic table?
    emitter.instruction("csel x11, xzr, x10, eq");                              // then there is no offset to report
    emitter.instruction("sub x10, x10, x13, lsl #3");                           // leave the dynamic table out of the slots
    emitter.instruction("lsr x10, x10, #4");                                    // sixteen bytes per slot
    for (op, label) in [
        (LazyOp::SlotCount, "slot_count"),
        (LazyOp::SwapDynamic, "swap_dynamic"),
        (LazyOp::DropDynamic, "drop_dynamic"),
    ] {
        emitter.instruction(&format!("cmp x2, #{}", op as i64));                // is it this primitive?
        emitter.instruction(&format!("b.eq __rt_lazy_op_{label}"));             // run it
    }
    emitter.instruction("cmp x3, x10");                                         // is the slot index in range?
    emitter.instruction("b.hs __rt_lazy_op_zero");                              // no: nothing to exchange or release
    emitter.instruction("lsl x12, x3, #4");                                     // slot index to bytes
    emitter.instruction("add x12, x12, #8");                                    // past the class id
    emitter.instruction("add x13, x0, x12");                                    // address of the object's slot
    emitter.instruction(&format!("cmp x2, #{}", LazyOp::BlankSlot as i64));     // release or exchange?
    emitter.instruction("b.eq __rt_lazy_op_blank");                             // release

    // -- exchange one slot --
    emitter.instruction("cbz x1, __rt_lazy_op_zero");                           // no template to exchange with
    emitter.instruction("add x14, x1, x12");                                    // address of the template's slot
    emitter.instruction("ldp x4, x5, [x13]");                                   // the object's value
    emitter.instruction("ldp x6, x7, [x14]");                                   // the template's value
    emitter.instruction("stp x6, x7, [x13]");                                   // the object takes the template's
    emitter.instruction("stp x4, x5, [x14]");                                   // the template takes the object's
    emitter.instruction("mov x0, #1");                                          // report the exchange
    emitter.instruction("ret");                                                 // return to the prelude

    // -- release one slot --
    emitter.label("__rt_lazy_op_blank");
    abi::emit_symbol_address(emitter, "x14", "_class_gc_desc_ptrs");
    emitter.instruction("ldr x14, [x14, x9, lsl #3]");                          // load the class's slot descriptor
    emitter.instruction("ldrb w15, [x14, x3]");                                 // load this slot's ownership tag
    emitter.instruction("cmp x15, #11");                                        // an owned reference cell?
    emitter.instruction("b.eq __rt_lazy_op_blank_reference");                   // its readers always follow the cell, so the slot keeps one
    emitter.instruction("ldr x0, [x13]");                                       // the payload to release
    abi::emit_load_int_immediate(
        emitter,
        "x9",
        crate::codegen_support::sentinels::UNINITIALIZED_TYPED_PROPERTY_SENTINEL,
    );
    emitter.instruction("stp xzr, x9, [x13]");                                  // leave the marker before any destructor can run
    emitter.instruction("cmp x15, #10");                                        // a callable descriptor?
    emitter.instruction("b.eq __rt_lazy_op_blank_callable");                    // it has its own release
    emitter.instruction("cmp x15, #1");                                         // a string?
    emitter.instruction("b.eq __rt_lazy_op_blank_runtime");                     // release it
    emitter.instruction("sub x15, x15, #4");                                    // tags four to seven are heap values
    emitter.instruction("cmp x15, #3");                                         // array, hash, object or boxed value?
    emitter.instruction("b.hi __rt_lazy_op_zero");                              // a scalar owns nothing
    emitter.label("__rt_lazy_op_blank_runtime");
    emitter.instruction("b __rt_decref_any");                                   // release the value and return
    emitter.label("__rt_lazy_op_blank_callable");
    emitter.instruction("b __rt_callable_descriptor_release");                  // release the descriptor and return
    emitter.label("__rt_lazy_op_blank_reference");
    emitter.instruction("stp x29, x30, [sp, #-32]!");                           // preserve the frame linkage
    emitter.instruction("mov x29, sp");                                         // establish the helper frame
    emitter.instruction("str x13, [sp, #16]");                                  // keep the slot address
    emitter.instruction("ldr x0, [x13]");                                       // the cell the slot holds
    emitter.instruction("bl __rt_reference_cell_shared_owner");                 // the managed cell, or zero
    emitter.instruction("cbz x0, __rt_lazy_op_blank_reference_done");           // a borrowed cell is not this object's to replace
    emitter.instruction("ldr x0, [sp, #16]");                                   // the slot address
    emitter.instruction("bl __rt_reference_property_unset");                    // leave a fresh uninitialized cell, then release the old one
    emitter.label("__rt_lazy_op_blank_reference_done");
    emitter.instruction("ldp x29, x30, [sp], #32");                             // restore the frame linkage
    emitter.instruction("b __rt_lazy_op_zero");                                 // done

    // -- dynamic properties --
    emitter.label("__rt_lazy_op_swap_dynamic");
    emitter.instruction("cbz x11, __rt_lazy_op_zero");                          // the class keeps no table
    emitter.instruction("cbz x1, __rt_lazy_op_zero");                           // no template to exchange with
    emitter.instruction("ldr x4, [x0, x11]");                                   // the object's table
    emitter.instruction("ldr x5, [x1, x11]");                                   // the template's table
    emitter.instruction("str x5, [x0, x11]");                                   // the object takes the template's
    emitter.instruction("str x4, [x1, x11]");                                   // the template takes the object's
    emitter.instruction("b __rt_lazy_op_zero");                                 // done
    emitter.label("__rt_lazy_op_drop_dynamic");
    emitter.instruction("cbz x11, __rt_lazy_op_zero");                          // the class keeps no table
    emitter.instruction("ldr x4, [x0, x11]");                                   // the table to release
    emitter.instruction("str xzr, [x0, x11]");                                  // detach it first
    emitter.instruction("mov x0, x4");                                          // pass it to the release
    emitter.instruction("b __rt_decref_any");                                   // release the table and return

    emitter.label("__rt_lazy_op_slot_count");
    emitter.instruction("mov x0, x10");                                         // answer the slot count
    emitter.instruction("ret");                                                 // return to the prelude

    // -- header state --
    emitter.label("__rt_lazy_op_status");
    emitter.instruction("ldr x9, [x0, #-8]");                                   // read the heap kind word
    emitter.instruction(&format!("ubfx x0, x9, #{LAZY_OBJECT_BIT}, #1"));       // isolate the lazy bit
    emitter.instruction("ret");                                                 // return to the prelude
    emitter.label("__rt_lazy_op_mark");
    emitter.instruction("ldr x9, [x0, #-8]");                                   // read the heap kind word
    emitter.instruction("orr x9, x9, #0x6000");                                 // lazy, and never destructed while it is
    emitter.instruction("str x9, [x0, #-8]");                                   // publish the state
    emitter.instruction("b __rt_lazy_op_zero");                                 // done
    emitter.label("__rt_lazy_op_access_kind");
    abi::emit_symbol_address(emitter, "x9", "_elephc_lazy_access_kind");
    emitter.instruction("ldr x0, [x9]");                                        // the kind the property instruction left
    emitter.instruction("str xzr, [x9]");                                       // it describes this touch only
    emitter.instruction("ret");                                                 // return to the prelude
    // -- the property descriptor whose offset is that of the slot --
    emitter.label("__rt_lazy_op_slot_is_typed");
    emitter.instruction("stp x29, x30, [sp, #-32]!");                           // preserve the caller frame
    emitter.instruction("mov x29, sp");                                         // establish the helper frame
    emitter.instruction("str x3, [sp, #16]");                                   // preserve the slot index
    emitter.instruction("bl __rt_vd_obj_desc");                                 // x0 = the class's property descriptors
    emitter.instruction("ldr x3, [sp, #16]");                                   // reload the slot index
    emitter.instruction("ldp x29, x30, [sp], #32");                             // release the helper frame
    emitter.instruction("lsl x3, x3, #4");                                      // sixteen bytes per slot
    emitter.instruction("add x3, x3, #8");                                      // past the class id
    emitter.instruction("ldr x9, [x0], #8");                                    // the row count, then the first row
    emitter.label("__rt_lazy_op_slot_is_typed_next");
    emitter.instruction("cbz x9, __rt_lazy_op_zero");                           // no row describes the slot
    emitter.instruction("ldr x10, [x0, #16]");                                  // the offset of the row's property
    emitter.instruction("cmp x10, x3");                                         // is it the slot?
    emitter.instruction("b.eq __rt_lazy_op_slot_is_typed_found");               // yes: read its type
    emitter.instruction(&format!("add x0, x0, #{VD_DESC_ROW_BYTES}"));          // step to the next row
    emitter.instruction("sub x9, x9, #1");                                      // one row less
    emitter.instruction("b __rt_lazy_op_slot_is_typed_next");                   // look at it
    emitter.label("__rt_lazy_op_slot_is_typed_found");
    emitter.instruction("ldr x9, [x0, #40]");                                   // the length of the declared type's text
    emitter.instruction("cmp x9, #0");                                          // an untyped property has none
    emitter.instruction("cset x0, ne");                                         // answer the question
    emitter.instruction("ret");                                                 // return to the prelude
    // -- a frame without a reader is not listed --
    emitter.label("__rt_lazy_op_hide_frame");
    abi::emit_load_symbol_to_reg(emitter, "x10", "_exc_call_frame_top", 0);
    emitter.label("__rt_lazy_op_hide_frame_next");
    emitter.instruction("cbz x10, __rt_lazy_op_zero");                          // the calling function published no frame
    emitter.instruction("ldp x11, x12, [x10, #16]");                            // the record's frame pointer and frame reader
    emitter.instruction("cmp x11, x29");                                        // is it the calling function's?
    emitter.instruction("ccmp x12, #0, #4, eq");                                // and its frame rather than an operand it holds?
    emitter.instruction("b.ne __rt_lazy_op_hide_frame_found");                  // yes: hide it
    emitter.instruction("ldr x10, [x10]");                                      // the record published before
    emitter.instruction("b __rt_lazy_op_hide_frame_next");                      // look at it
    emitter.label("__rt_lazy_op_hide_frame_found");
    emitter.instruction("str xzr, [x10, #24]");                                 // forget its frame reader
    emitter.instruction("b __rt_lazy_op_zero");                                 // nothing to answer
    emitter.label("__rt_lazy_op_mark_proxy");
    emitter.instruction("ldr x9, [x0, #-8]");                                   // read the heap kind word
    emitter.instruction("orr x9, x9, #0x7000");                                 // lazy, a proxy, and never destructed itself
    emitter.instruction("str x9, [x0, #-8]");                                   // publish the state
    emitter.instruction("b __rt_lazy_op_zero");                                 // done
    emitter.label("__rt_lazy_op_unmark");
    emitter.instruction("ldr x9, [x0, #-8]");                                   // read the heap kind word
    emitter.instruction("and x9, x9, #0xffffffffffff8fff");                     // an ordinary object again
    emitter.instruction("str x9, [x0, #-8]");                                   // publish the state
    emitter.instruction("b __rt_lazy_op_zero");                                 // done
    emitter.label("__rt_lazy_op_hide");
    emitter.instruction("ldr x9, [x0, #-8]");                                   // read the heap kind word
    emitter.instruction("orr x9, x9, #0x4000");                                 // a template never runs __destruct()
    emitter.instruction("str x9, [x0, #-8]");                                   // publish the state
    emitter.instruction("b __rt_object_handle_release");                        // php allocates no object here: give the handle back

    emitter.label("__rt_lazy_op_destruct");
    emitter.instruction("stp x29, x30, [sp, #-32]!");                           // preserve the frame linkage
    emitter.instruction("mov x29, sp");                                         // establish the helper frame
    emitter.instruction("str x0, [sp, #16]");                                   // keep the object across user code
    emitter.instruction("bl __rt_call_object_destructor");                      // run __destruct() on the live object
    emitter.instruction("ldr x0, [sp, #16]");                                   // reload the object
    emitter.instruction("ldr w9, [x0, #-12]");                                  // read its reference count
    emitter.instruction("and w9, w9, #0x7fffffff");                             // it survives: drop the destruction-in-progress mark
    emitter.instruction("str w9, [x0, #-12]");                                  // let its last release free it again
    emitter.instruction("ldp x29, x30, [sp], #32");                             // restore the frame linkage
    emitter.instruction("ret");                                                 // return to the prelude

    // -- property rows --
    emitter.label("__rt_lazy_op_row_count");
    emitter.instruction("b __rt_obj_prop_cast_count");                          // the rows an (array) cast walks
    emitter.label("__rt_lazy_op_row_slot");
    emit_row_address_aarch64(emitter, "x3", "__rt_lazy_op_zero");
    emitter.instruction("ldr x0, [x13, #16]");                                  // the row's slot offset
    emitter.instruction("sub x0, x0, #8");                                      // without the class id
    emitter.instruction("lsr x0, x0, #4");                                      // sixteen bytes per slot
    emitter.instruction("ret");                                                 // return to the prelude
    emitter.label("__rt_lazy_op_zero");
    emitter.instruction("mov x0, #0");                                          // nothing to report
    emitter.instruction("ret");                                                 // return to the prelude
}

/// Leaves the address of serialize-property row `index` of the object in x0 in x13.
fn emit_row_address_aarch64(emitter: &mut Emitter, index: &str, missing: &str) {
    emitter.instruction("ldr x9, [x0]");                                        // read the runtime class id
    abi::emit_symbol_address(emitter, "x10", "_class_gc_desc_count");
    emitter.instruction("ldr x10, [x10]");                                      // load the class table extent
    emitter.instruction("cmp x9, x10");                                         // is the class described?
    emitter.instruction(&format!("b.hs {missing}"));                            // no: it has no rows
    abi::emit_symbol_address(emitter, "x11", "_class_serprop_ptrs");
    emitter.instruction("ldr x11, [x11, x9, lsl #3]");                          // load the class's rows
    emitter.instruction("ldr x12, [x11]");                                      // load the row count
    emitter.instruction(&format!("cmp {index}, x12"));                          // is the row in range?
    emitter.instruction(&format!("b.hs {missing}"));                            // no: nothing there
    emitter.instruction("add x13, x11, #8");                                    // past the row count
    emitter.instruction(&format!("add x13, x13, {index}, lsl #5"));             // thirty-two bytes per row
}

/// Emits `__rt_lazy_key(x0 object, x1 row) -> x1/x2`, the mangled name of a row whatever its state.
fn emit_key_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: lazy_key ---");
    emitter.label_global("__rt_lazy_key");
    emitter.instruction("cbz x0, __rt_lazy_key_none");                          // a non-object has no rows
    emit_row_address_aarch64(emitter, "x1", "__rt_lazy_key_none");
    emitter.instruction("ldp x1, x2, [x13]");                                   // the static key bytes
    emitter.instruction("ret");                                                 // return to the prelude
    emitter.label("__rt_lazy_key_none");
    abi::emit_symbol_address(emitter, "x1", "_class_name_missing");
    emitter.instruction("mov x2, #0");                                          // the empty string
    emitter.instruction("ret");                                                 // return to the prelude
}

/// Emits `__rt_lazy_touch(rdi object, rsi name, rdx length)`; an empty name always initializes.
fn emit_touch_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: lazy_touch ---");
    emitter.label_global("__rt_lazy_touch");
    emitter.instruction("test rdi, rdi");                                       // no object?
    emitter.instruction("jz __rt_lazy_touch_ret");                              // nothing to initialize
    emitter.instruction(&format!("test QWORD PTR [rdi - 8], {:#x}", 1u32 << LAZY_OBJECT_BIT)); // an uninitialized lazy object?
    emitter.instruction("jz __rt_lazy_touch_ret");                              // an ordinary object leaves at once
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 112");                                        // reserve the register save area
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // preserve the internal argument register
    emitter.instruction("mov QWORD PTR [rbp - 16], rdi");                       // preserve the object
    emitter.instruction("mov QWORD PTR [rbp - 24], rsi");                       // preserve the name pointer
    emitter.instruction("mov QWORD PTR [rbp - 32], rdx");                       // preserve the name length
    emitter.instruction("mov QWORD PTR [rbp - 40], rcx");                       // preserve argument four
    emitter.instruction("mov QWORD PTR [rbp - 48], r8");                        // preserve argument five
    emitter.instruction("mov QWORD PTR [rbp - 56], r9");                        // preserve argument six
    emitter.instruction("mov QWORD PTR [rbp - 64], 0");                         // no real instance yet
    abi::emit_symbol_address(emitter, "r10", "_elephc_lazy_touch_fn");
    emitter.instruction("cmp QWORD PTR [r10], 0");                              // is a compiled initializer present?
    emitter.instruction("je __rt_lazy_touch_done");                             // a program without lazy objects has none
    emit_diagnostic_site(emitter, 88, true);
    emitter.instruction("mov rdi, QWORD PTR [rbp - 16]");                       // the object
    emitter.instruction("mov rsi, QWORD PTR [rbp - 24]");                       // the name pointer
    emitter.instruction("mov rdx, QWORD PTR [rbp - 32]");                       // the name length
    emitter.instruction("call __rt_lazy_ask");                                  // initialize; answers null, the Throwable raised or [real instance]
    emitter.instruction("mov QWORD PTR [rbp - 72], rax");                       // keep the boxed answer
    emit_diagnostic_site(emitter, 88, false);
    emitter.instruction("mov rax, QWORD PTR [rbp - 72]");                       // reload the boxed answer
    emitter.instruction("call __rt_mixed_unbox");                               // expose its tag
    emitter.instruction("cmp rax, 4");                                          // a proxy, which answers its real instance?
    emitter.instruction("jne __rt_lazy_touch_plain");                           // the access stays on the object
    emitter.instruction(&format!("mov rax, QWORD PTR [rdi + {FIRST_ELEMENT}]"));    // the box the prelude keeps for the proxy
    emitter.instruction("mov QWORD PTR [rbp - 64], rax");                       // report it to the caller
    emitter.instruction("call __rt_mixed_unbox");                               // expose the real instance
    emitter.instruction("mov QWORD PTR [rbp - 16], rdi");                       // it takes the place of the proxy
    emitter.instruction("mov eax, 4");                                          // the answer is not a Throwable
    emitter.label("__rt_lazy_touch_plain");
    emitter.instruction("cmp rax, 6");                                          // did the initializer raise?
    emitter.instruction("mov rax, QWORD PTR [rbp - 72]");                       // the boxed answer, owned by this frame
    emitter.instruction("je __rt_lazy_touch_throw");                            // propagate the Throwable
    emitter.instruction("call __rt_decref_mixed");                              // release the null answer
    emitter.label("__rt_lazy_touch_done");
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // restore the internal argument register
    emitter.instruction("mov rdi, QWORD PTR [rbp - 16]");                       // restore the object
    emitter.instruction("mov rsi, QWORD PTR [rbp - 24]");                       // restore the name pointer
    emitter.instruction("mov rdx, QWORD PTR [rbp - 32]");                       // restore the name length
    emitter.instruction("mov rcx, QWORD PTR [rbp - 40]");                       // restore argument four
    emitter.instruction("mov r8, QWORD PTR [rbp - 48]");                        // restore argument five
    emitter.instruction("mov r9, QWORD PTR [rbp - 56]");                        // restore argument six
    emitter.instruction("mov r11, QWORD PTR [rbp - 64]");                       // the box of the real instance, or zero
    emitter.instruction("leave");                                               // release the register save area
    emitter.label("__rt_lazy_touch_ret");
    emitter.instruction("ret");                                                 // the object is usable
    emitter.label("__rt_lazy_touch_throw");
    emitter.instruction("leave");                                               // restore the caller frame before unwinding
    emitter.instruction("jmp __rt_throw_boxed_destructor_exception");           // transfer the owned box to native throw state
}

/// Emits `__rt_lazy_forget(rax object)`, which drops what the prelude keeps for a dying lazy object.
fn emit_forget_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: lazy_forget ---");
    emitter.label_global("__rt_lazy_forget");
    emitter.instruction(&format!("test QWORD PTR [rax - 8], {:#x}", 1u32 << LAZY_OBJECT_BIT)); // only a lazy object has an entry
    emitter.instruction("jz __rt_lazy_forget_ret");                             // an ordinary object leaves at once
    abi::emit_symbol_address(emitter, "r10", "_elephc_lazy_forget_fn");
    emitter.instruction("cmp QWORD PTR [r10], 0");                              // is the compiled release present?
    emitter.instruction("je __rt_lazy_forget_ret");                             // absent without lazy objects
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer and align the calls
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("call __rt_object_handle_of");                          // the entry is keyed by the object handle
    emitter.instruction("mov rdi, rax");                                        // pass the handle
    abi::emit_symbol_address(emitter, "r10", "_elephc_lazy_forget_fn");
    emitter.instruction("call QWORD PTR [r10]");                                // drop the template and the initializer
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.label("__rt_lazy_forget_ret");
    emitter.instruction("ret");                                                 // continue the release
}

/// Emits `__rt_lazy_op(rdi object, rsi template, rdx op, rcx index) -> rax`; see [`LazyOp`].
fn emit_op_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: lazy_op ---");
    emitter.label_global("__rt_lazy_op");
    emitter.instruction("test rdi, rdi");                                       // a non-object?
    emitter.instruction("jz __rt_lazy_op_zero");                                // it has no lazy state
    for (op, label) in [
        (LazyOp::Status, "status"),
        (LazyOp::Mark, "mark"),
        (LazyOp::Unmark, "unmark"),
        (LazyOp::Hide, "hide"),
        (LazyOp::RowCount, "row_count"),
        (LazyOp::RowSlot, "row_slot"),
        (LazyOp::Destruct, "destruct"),
        (LazyOp::MarkProxy, "mark_proxy"),
        (LazyOp::AccessKind, "access_kind"),
        (LazyOp::SlotIsTyped, "slot_is_typed"),
        (LazyOp::HideFrame, "hide_frame"),
    ] {
        emitter.instruction(&format!("cmp rdx, {}", op as i64));                // is it this primitive?
        emitter.instruction(&format!("je __rt_lazy_op_{label}"));               // run it
    }
    // -- the layout primitives: r9 = class id, r10 = slot count, r11 = dynamic-table offset or 0 --
    emitter.instruction("mov r9, QWORD PTR [rdi]");                             // read the runtime class id
    abi::emit_symbol_address(emitter, "rax", "_class_gc_desc_count");
    emitter.instruction("cmp r9, QWORD PTR [rax]");                             // is the class described?
    emitter.instruction("jae __rt_lazy_op_zero");                               // no: it has no declared slots
    abi::emit_symbol_address(emitter, "rax", "_class_object_payload_sizes");
    emitter.instruction("mov r10, QWORD PTR [rax + r9 * 8]");                   // load the payload size
    emitter.instruction("sub r10, 8");                                          // the last word of the payload, or the end of the slots
    abi::emit_symbol_address(emitter, "rax", "_class_object_dynamic_prop_flags");
    emitter.instruction("mov r8, QWORD PTR [rax + r9 * 8]");                    // does the class keep a dynamic table?
    emitter.instruction("xor r11d, r11d");                                      // assume there is no offset to report
    emitter.instruction("test r8, r8");                                         // is there a dynamic table?
    emitter.instruction("cmovnz r11, r10");                                     // it is the last word of the payload
    emitter.instruction("shl r8, 3");                                           // the table takes eight bytes
    emitter.instruction("sub r10, r8");                                         // leave it out of the slots
    emitter.instruction("shr r10, 4");                                          // sixteen bytes per slot
    for (op, label) in [
        (LazyOp::SlotCount, "slot_count"),
        (LazyOp::SwapDynamic, "swap_dynamic"),
        (LazyOp::DropDynamic, "drop_dynamic"),
    ] {
        emitter.instruction(&format!("cmp rdx, {}", op as i64));                // is it this primitive?
        emitter.instruction(&format!("je __rt_lazy_op_{label}"));               // run it
    }
    emitter.instruction("cmp rcx, r10");                                        // is the slot index in range?
    emitter.instruction("jae __rt_lazy_op_zero");                               // no: nothing to exchange or release
    emitter.instruction("mov r8, rcx");                                         // slot index to bytes
    emitter.instruction("shl r8, 4");                                           // sixteen bytes per slot
    emitter.instruction("add r8, 8");                                           // past the class id
    emitter.instruction(&format!("cmp rdx, {}", LazyOp::BlankSlot as i64));     // release or exchange?
    emitter.instruction("je __rt_lazy_op_blank");                               // release

    // -- exchange one slot --
    emitter.instruction("test rsi, rsi");                                       // is there a template?
    emitter.instruction("jz __rt_lazy_op_zero");                                // nothing to exchange with
    for word in [0, 8] {
        emitter.instruction(&format!("mov r10, QWORD PTR [rdi + r8 + {word}]")); // the object's word
        emitter.instruction(&format!("mov r11, QWORD PTR [rsi + r8 + {word}]")); // the template's word
        emitter.instruction(&format!("mov QWORD PTR [rdi + r8 + {word}], r11")); // the object takes the template's
        emitter.instruction(&format!("mov QWORD PTR [rsi + r8 + {word}], r10")); // the template takes the object's
    }
    emitter.instruction("mov eax, 1");                                          // report the exchange
    emitter.instruction("ret");                                                 // return to the prelude

    // -- release one slot --
    emitter.label("__rt_lazy_op_blank");
    abi::emit_symbol_address(emitter, "rax", "_class_gc_desc_ptrs");
    emitter.instruction("mov rax, QWORD PTR [rax + r9 * 8]");                   // load the class's slot descriptor
    emitter.instruction("movzx r9d, BYTE PTR [rax + rcx]");                     // load this slot's ownership tag
    emitter.instruction("cmp r9d, 11");                                         // an owned reference cell?
    emitter.instruction("je __rt_lazy_op_blank_reference");                     // its readers always follow the cell, so the slot keeps one
    emitter.instruction("mov rax, QWORD PTR [rdi + r8]");                       // the payload to release
    emitter.instruction("mov QWORD PTR [rdi + r8], 0");                         // detach it before any destructor can run
    abi::emit_load_int_immediate(
        emitter,
        "r10",
        crate::codegen_support::sentinels::UNINITIALIZED_TYPED_PROPERTY_SENTINEL,
    );
    emitter.instruction("mov QWORD PTR [rdi + r8 + 8], r10");                   // leave the uninitialized marker
    emitter.instruction("cmp r9d, 10");                                         // a callable descriptor?
    emitter.instruction("je __rt_callable_descriptor_release");                 // release the descriptor and return
    emitter.instruction("cmp r9d, 1");                                          // a string?
    emitter.instruction("je __rt_decref_any");                                  // release it and return
    emitter.instruction("sub r9d, 4");                                          // tags four to seven are heap values
    emitter.instruction("cmp r9d, 3");                                          // array, hash, object or boxed value?
    emitter.instruction("jbe __rt_decref_any");                                 // release it and return
    emitter.instruction("jmp __rt_lazy_op_zero");                               // a scalar owns nothing
    emitter.label("__rt_lazy_op_blank_reference");
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 16");                                         // reserve the slot address, aligned
    emitter.instruction("lea rax, [rdi + r8]");                                 // the slot address
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // keep it across the ownership test
    emitter.instruction("mov rax, QWORD PTR [rax]");                            // the cell the slot holds
    emitter.instruction("call __rt_reference_cell_shared_owner");               // the managed cell, or zero
    emitter.instruction("test rax, rax");                                       // is it this object's cell?
    emitter.instruction("jz __rt_lazy_op_blank_reference_done");                // a borrowed cell is not its to replace
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // the slot address
    emitter.instruction("call __rt_reference_property_unset");                  // leave a fresh uninitialized cell, then release the old one
    emitter.label("__rt_lazy_op_blank_reference_done");
    emitter.instruction("leave");                                               // restore the caller frame
    emitter.instruction("jmp __rt_lazy_op_zero");                               // done

    // -- dynamic properties --
    emitter.label("__rt_lazy_op_swap_dynamic");
    emitter.instruction("test r11, r11");                                       // does the class keep a table?
    emitter.instruction("jz __rt_lazy_op_zero");                                // no
    emitter.instruction("test rsi, rsi");                                       // is there a template?
    emitter.instruction("jz __rt_lazy_op_zero");                                // nothing to exchange with
    emitter.instruction("mov r8, QWORD PTR [rdi + r11]");                       // the object's table
    emitter.instruction("mov r9, QWORD PTR [rsi + r11]");                       // the template's table
    emitter.instruction("mov QWORD PTR [rdi + r11], r9");                       // the object takes the template's
    emitter.instruction("mov QWORD PTR [rsi + r11], r8");                       // the template takes the object's
    emitter.instruction("jmp __rt_lazy_op_zero");                               // done
    emitter.label("__rt_lazy_op_drop_dynamic");
    emitter.instruction("test r11, r11");                                       // does the class keep a table?
    emitter.instruction("jz __rt_lazy_op_zero");                                // no
    emitter.instruction("mov rax, QWORD PTR [rdi + r11]");                      // the table to release
    emitter.instruction("mov QWORD PTR [rdi + r11], 0");                        // detach it first
    emitter.instruction("jmp __rt_decref_any");                                 // release the table and return

    emitter.label("__rt_lazy_op_slot_count");
    emitter.instruction("mov rax, r10");                                        // answer the slot count
    emitter.instruction("ret");                                                 // return to the prelude

    // -- header state --
    emitter.label("__rt_lazy_op_status");
    emitter.instruction("mov rax, QWORD PTR [rdi - 8]");                        // read the heap kind word
    emitter.instruction(&format!("shr rax, {LAZY_OBJECT_BIT}"));                // position the lazy bit
    emitter.instruction("and eax, 1");                                          // isolate it
    emitter.instruction("ret");                                                 // return to the prelude
    emitter.label("__rt_lazy_op_mark");
    emitter.instruction("or QWORD PTR [rdi - 8], 0x6000");                      // lazy, and never destructed while it is
    emitter.instruction("jmp __rt_lazy_op_zero");                               // done
    emitter.label("__rt_lazy_op_access_kind");
    abi::emit_symbol_address(emitter, "r10", "_elephc_lazy_access_kind");
    emitter.instruction("xor eax, eax");                                        // the word describes this touch only
    emitter.instruction("xchg rax, QWORD PTR [r10]");                           // the kind the property instruction left
    emitter.instruction("ret");                                                 // return to the prelude
    // -- the property descriptor whose offset is that of the slot --
    emitter.label("__rt_lazy_op_slot_is_typed");
    emitter.instruction("push rcx");                                            // preserve the slot index and align the stack
    emitter.instruction("call __rt_vd_obj_desc");                               // rax = the class's property descriptors
    emitter.instruction("pop rcx");                                             // reload the slot index
    emitter.instruction("shl rcx, 4");                                          // sixteen bytes per slot
    emitter.instruction("add rcx, 8");                                          // past the class id
    emitter.instruction("mov r9, QWORD PTR [rax]");                             // the row count
    emitter.instruction("add rax, 8");                                          // the first row
    emitter.label("__rt_lazy_op_slot_is_typed_next");
    emitter.instruction("test r9, r9");                                         // no row describes the slot?
    emitter.instruction("jz __rt_lazy_op_zero");                                // then it has no type
    emitter.instruction("cmp QWORD PTR [rax + 16], rcx");                       // does the row describe the slot?
    emitter.instruction("je __rt_lazy_op_slot_is_typed_found");                 // yes: read its type
    emitter.instruction(&format!("add rax, {VD_DESC_ROW_BYTES}"));              // step to the next row
    emitter.instruction("dec r9");                                              // one row less
    emitter.instruction("jmp __rt_lazy_op_slot_is_typed_next");                 // look at it
    emitter.label("__rt_lazy_op_slot_is_typed_found");
    emitter.instruction("xor ecx, ecx");                                        // an untyped property has no type text
    emitter.instruction("cmp QWORD PTR [rax + 40], 0");                         // the length of the declared type's text
    emitter.instruction("setne cl");                                            // answer the question
    emitter.instruction("mov rax, rcx");                                        // in the result register
    emitter.instruction("ret");                                                 // return to the prelude
    // -- a frame without a reader is not listed --
    emitter.label("__rt_lazy_op_hide_frame");
    abi::emit_load_symbol_to_reg(emitter, "r10", "_exc_call_frame_top", 0);
    emitter.label("__rt_lazy_op_hide_frame_next");
    emitter.instruction("test r10, r10");                                       // did the calling function publish no frame?
    emitter.instruction("jz __rt_lazy_op_zero");                                // then there is none to hide
    emitter.instruction("cmp QWORD PTR [r10 + 16], rbp");                       // is the record the calling function's?
    emitter.instruction("jne __rt_lazy_op_hide_frame_older");                   // no: look at the one before
    emitter.instruction("cmp QWORD PTR [r10 + 24], 0");                         // its frame, rather than an operand it holds?
    emitter.instruction("jne __rt_lazy_op_hide_frame_found");                   // yes: hide it
    emitter.label("__rt_lazy_op_hide_frame_older");
    emitter.instruction("mov r10, QWORD PTR [r10]");                            // the record published before
    emitter.instruction("jmp __rt_lazy_op_hide_frame_next");                    // look at it
    emitter.label("__rt_lazy_op_hide_frame_found");
    emitter.instruction("mov QWORD PTR [r10 + 24], 0");                         // forget its frame reader
    emitter.instruction("jmp __rt_lazy_op_zero");                               // nothing to answer
    emitter.label("__rt_lazy_op_mark_proxy");
    emitter.instruction("or QWORD PTR [rdi - 8], 0x7000");                      // lazy, a proxy, and never destructed itself
    emitter.instruction("jmp __rt_lazy_op_zero");                               // done
    emitter.label("__rt_lazy_op_unmark");
    emitter.instruction("and QWORD PTR [rdi - 8], -28673");                     // an ordinary object again
    emitter.instruction("jmp __rt_lazy_op_zero");                               // done
    emitter.label("__rt_lazy_op_hide");
    emitter.instruction("or QWORD PTR [rdi - 8], 0x4000");                      // a template never runs __destruct()
    emitter.instruction("mov rax, rdi");                                        // pass the object to the handle pool
    emitter.instruction("jmp __rt_object_handle_release");                      // php allocates no object here: give the handle back

    emitter.label("__rt_lazy_op_destruct");
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 16");                                         // reserve an aligned spill slot
    emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                        // keep the object across user code
    emitter.instruction("call __rt_call_object_destructor");                    // run __destruct() on the live object
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // reload the object
    emitter.instruction("and DWORD PTR [rdi - 12], 0x7fffffff");                // it survives: drop the destruction-in-progress mark
    emitter.instruction("leave");                                               // release the helper frame
    emitter.instruction("ret");                                                 // return to the prelude

    // -- property rows --
    emitter.label("__rt_lazy_op_row_count");
    emitter.instruction("jmp __rt_obj_prop_cast_count");                        // the rows an (array) cast walks
    emitter.label("__rt_lazy_op_row_slot");
    emit_row_address_x86_64(emitter, "rcx", "__rt_lazy_op_zero");
    emitter.instruction("mov rax, QWORD PTR [r11 + 16]");                       // the row's slot offset
    emitter.instruction("sub rax, 8");                                          // without the class id
    emitter.instruction("shr rax, 4");                                          // sixteen bytes per slot
    emitter.instruction("ret");                                                 // return to the prelude
    emitter.label("__rt_lazy_op_zero");
    emitter.instruction("xor eax, eax");                                        // nothing to report
    emitter.instruction("ret");                                                 // return to the prelude
}

/// Leaves the address of serialize-property row `index` of the object in rdi in r11.
fn emit_row_address_x86_64(emitter: &mut Emitter, index: &str, missing: &str) {
    emitter.instruction("mov r9, QWORD PTR [rdi]");                             // read the runtime class id
    abi::emit_symbol_address(emitter, "r10", "_class_gc_desc_count");
    emitter.instruction("cmp r9, QWORD PTR [r10]");                             // is the class described?
    emitter.instruction(&format!("jae {missing}"));                             // no: it has no rows
    abi::emit_symbol_address(emitter, "r11", "_class_serprop_ptrs");
    emitter.instruction("mov r11, QWORD PTR [r11 + r9 * 8]");                   // load the class's rows
    emitter.instruction(&format!("cmp {index}, QWORD PTR [r11]"));              // is the row in range?
    emitter.instruction(&format!("jae {missing}"));                             // no: nothing there
    emitter.instruction(&format!("mov r9, {index}"));                           // row index to bytes
    emitter.instruction("shl r9, 5");                                           // thirty-two bytes per row
    emitter.instruction("lea r11, [r11 + r9 + 8]");                             // past the row count
}

/// Emits `__rt_lazy_key(rdi object, rsi row) -> rax/rdx`, the mangled name of a row whatever its state.
fn emit_key_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: lazy_key ---");
    emitter.label_global("__rt_lazy_key");
    emitter.instruction("test rdi, rdi");                                       // a non-object?
    emitter.instruction("jz __rt_lazy_key_none");                               // it has no rows
    emit_row_address_x86_64(emitter, "rsi", "__rt_lazy_key_none");
    emitter.instruction("mov rax, QWORD PTR [r11]");                            // the static key bytes
    emitter.instruction("mov rdx, QWORD PTR [r11 + 8]");                        // their length
    emitter.instruction("ret");                                                 // return to the prelude
    emitter.label("__rt_lazy_key_none");
    abi::emit_symbol_address(emitter, "rax", "_class_name_missing");
    emitter.instruction("xor edx, edx");                                        // the empty string
    emitter.instruction("ret");                                                 // return to the prelude
}
