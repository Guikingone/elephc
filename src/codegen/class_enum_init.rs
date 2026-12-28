//! Purpose:
//! Creates the enum cases a class's constants and property defaults name at the moment php does:
//! when the class is first instantiated or one of its static properties is first used.
//!
//! Called from:
//! - `lower_inst::runtime_calls` for `RuntimeCallTarget::ClassEnumCases` (a class the source names).
//! - `lower_inst::objects::dynamic_new_table` for a class named at run time.
//! - `block_emit::emit_module()` (the routines) and `web::emit_web_reset()` (the flags).
//!
//! Key details:
//! - One routine and one flag per class that creates cases; every other class costs nothing. A
//!   site that ran already pays one load and one branch.
//! - The routines keep every integer register but the scratch one a symbol store borrows
//!   (`x9`, `r10`/`r11`): they only call the lazy case materializers, which save them all.
//! - The cases are per request under `--web`, so the flags are cleared with their slots.

use crate::codegen::abi;
use crate::codegen::data_section::DataSection;
use crate::codegen::emit::Emitter;
use crate::codegen::platform::Arch;
use crate::codegen_support::data_section::DataWord;
use crate::ir::Module;

use super::context::FunctionContext;

/// Frame of a routine: the saved frame linkage only.
const ROUTINE_FRAME_SIZE: usize = 16;

/// Label of the routine that creates the cases of class `class_id`.
fn routine_symbol(class_id: u64) -> String {
    format!("_class_enum_cases_{class_id}")
}

/// Label of the word set once the cases of class `class_id` exist.
fn flag_symbol(class_id: u64) -> String {
    format!("_class_enum_cases_done_{class_id}")
}

/// Calls the routine of `class_id` unless its cases already exist.
pub(super) fn emit_guarded_call(ctx: &mut FunctionContext<'_>, class_id: u64) {
    if !ctx.module.class_enum_cases.contains_key(&class_id) {
        return;
    }
    let done = ctx.next_label("class_enum_cases_done");
    let result = abi::int_result_reg(ctx.emitter);
    ctx.data.add_comm(flag_symbol(class_id), 8);
    abi::emit_load_symbol_to_reg(ctx.emitter, result, &flag_symbol(class_id), 0);
    abi::emit_branch_if_int_result_nonzero(ctx.emitter, &done);
    abi::emit_call_label(ctx.emitter, &routine_symbol(class_id));
    ctx.emitter.label(&done);
}

/// Calls the routine of the class whose id is in `x11` (AArch64) or `r11` (x86_64). The class must
/// have one. Uses `x10`/`r10` besides, and `x9` as scratch; keeps every other integer register.
pub(super) fn emit_call_by_class_id(ctx: &mut FunctionContext<'_>) {
    let classes = &ctx.module.class_enum_cases;
    let count = classes.keys().next_back().map_or(0, |last| last + 1);
    let words = (0..count)
        .map(|id| match classes.contains_key(&id) {
            true => DataWord::Symbol(routine_symbol(id)),
            false => DataWord::U64(0),
        })
        .collect();
    let table = ctx.data.add_words(words);
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            abi::emit_symbol_address(ctx.emitter, "x10", &table);
            ctx.emitter.instruction("ldr x10, [x10, x11, lsl #3]");             // the class's routine
            ctx.emitter.instruction("blr x10");                                 // create its enum cases
        }
        Arch::X86_64 => {
            abi::emit_symbol_address(ctx.emitter, "r10", &table);
            ctx.emitter.instruction("call QWORD PTR [r10 + r11 * 8]");          // create the class's enum cases
        }
    }
}

/// Emits one routine per class that creates enum cases.
pub(super) fn emit_routines(emitter: &mut Emitter, module: &Module, data: &mut DataSection) {
    for (class_id, cases) in &module.class_enum_cases {
        data.add_comm(flag_symbol(*class_id), 8);
        if emitter.target.arch == Arch::AArch64 {
            emitter.raw(".align 2");
        }
        emitter.blank();
        emitter.comment(&format!("--- enum cases created when class {class_id} is initialized ---"));
        emitter.label_global(&routine_symbol(*class_id));
        abi::emit_frame_prologue(emitter, ROUTINE_FRAME_SIZE);
        for (enum_name, case_name) in cases {
            super::enum_singletons::emit_materializer_call(emitter, module, enum_name, case_name);
        }
        let result = abi::int_result_reg(emitter);
        abi::emit_push_reg(emitter, result);
        abi::emit_load_int_immediate(emitter, result, 1);
        abi::emit_store_reg_to_symbol(emitter, result, &flag_symbol(*class_id), 0);
        abi::emit_pop_reg(emitter, result);
        abi::emit_frame_restore(emitter, ROUTINE_FRAME_SIZE);
        abi::emit_return(emitter);
    }
}

/// Clears every flag for the next request, whose enum case slots are cleared too.
pub(super) fn emit_flag_resets(emitter: &mut Emitter, module: &Module) {
    for class_id in module.class_enum_cases.keys() {
        abi::emit_store_zero_to_symbol(emitter, &flag_symbol(*class_id), 0);
    }
}
