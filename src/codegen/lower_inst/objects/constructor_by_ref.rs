//! Purpose:
//! Answers, for a `new $class(...)` site, whether the constructor of the class named at run time
//! takes one argument by reference.
//!
//! Called from:
//! - `lower_inst::runtime_calls` for `RuntimeCallTarget::ConstructorParameterIsByRef`.
//!
//! Key details:
//! - The answer is a lookup in a static table holding only the classes whose constructor binds that
//!   argument by reference, so a site costs O(1) code and a run-time lookup is one hash.
//! - A by-reference PROMOTED parameter keeps the caller's cell, borrowed, for the object's life. The
//!   `kept` table lists only those, for places the site can only bind through a temporary cell.
//! - A name the table does not hold (an interpreted class, an unknown class, a non-string operand)
//!   answers "by value"; the construction that follows reports what php reports for it.

use super::*;
use crate::codegen_support::data_section::DataWord;
use crate::codegen_support::object_template::{dynamic_new_index_slots, dynamic_new_index_words};
use crate::types::FunctionSig;

/// Words of one table record, the layout `__rt_dynamic_new_lookup` reads (name pointer, length).
const RECORD_WORDS: usize = 8;

/// The parameter index of the argument at `position` or named `name` when `signature` binds it by
/// reference; `usize::MAX` stands for the by-reference variadic tail.
fn by_reference_parameter(signature: &FunctionSig, position: usize, name: Option<&str>) -> Option<usize> {
    let regular = crate::types::call_args::regular_param_count(signature);
    let variadic_by_ref = signature.variadic.is_some()
        && signature.ref_params.last().copied().unwrap_or(false);
    let index = match name {
        None if position >= regular => return variadic_by_ref.then_some(usize::MAX),
        None => Some(position),
        Some(name) => crate::types::call_args::named_param_index(signature, regular, name),
    };
    match index {
        Some(index) => signature.ref_params.get(index).copied().unwrap_or(false).then_some(index),
        // An unknown named argument is collected by the variadic tail.
        None => variadic_by_ref.then_some(usize::MAX),
    }
}

/// Whether the constructor's parameter at `index` is promoted to a property that keeps the
/// reference, so the cell it is bound to must outlive the call.
fn keeps_reference(owner: &crate::types::ClassInfo, index: usize) -> bool {
    owner.constructor_param_to_prop.get(index).and_then(Option::as_ref).is_some_and(|property| {
        owner.visible_property_index(property)
            .is_some_and(|slot| owner.property_slot_owns_reference(slot))
            || owner.reference_properties.contains(property)
    })
}

/// Lowers the query: the operand is the class-name value of the `new`, the result a boolean.
pub(in crate::codegen::lower_inst) fn lower_constructor_parameter_is_by_ref(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
    position: u32,
    name: Option<crate::ir::DataId>,
    kept: bool,
) -> Result<()> {
    let class_name = expect_operand(inst, 0)?;
    let argument_name = match name {
        Some(id) => ctx.module.data.strings.get(id.as_raw() as usize).cloned(),
        None => None,
    };
    let key = php_symbol_key("__construct");
    let mut classes: Vec<&str> = ctx
        .module
        .class_infos
        .keys()
        .filter(|class| {
            crate::types::constructor_owner(&ctx.module.class_infos, class).is_some_and(|(_, owner)| {
                owner.methods.get(&key).is_some_and(|sig| {
                    by_reference_parameter(sig, position as usize, argument_name.as_deref())
                        .is_some_and(|index| !kept || keeps_reference(owner, index))
                })
            })
        })
        .map(String::as_str)
        .collect();
    classes.sort_unstable();
    let classes: Vec<String> = classes.into_iter().map(str::to_string).collect();
    let result_reg = abi::int_result_reg(ctx.emitter);
    if classes.is_empty() {
        abi::emit_load_int_immediate(ctx.emitter, result_reg, 0);
        return store_if_result(ctx, inst);
    }
    let names: Vec<&str> = classes.iter().map(String::as_str).collect();
    let mut words: Vec<DataWord> = dynamic_new_index_words(&names).into_iter().map(DataWord::U64).collect();
    for class in &classes {
        let (label, len) = ctx.data.add_string(class.as_bytes());
        words.push(DataWord::Symbol(label));
        words.push(DataWord::U64(len as u64));
        words.extend((2..RECORD_WORDS).map(|_| DataWord::U64(0)));
    }
    let table = ctx.data.add_words(words);
    let target = ctx.emitter.target;
    let by_value = ctx.next_label("constructor_by_ref_no_name");
    let done = ctx.next_label("constructor_by_ref_done");
    let (pointer, length) = (abi::int_arg_reg_name(target, 0), abi::int_arg_reg_name(target, 1));
    if ctx.value_php_type(class_name)?.codegen_repr() == PhpType::Str {
        ctx.load_string_value_to_regs(class_name, pointer, length)?;
    } else {
        ctx.load_value_to_result(class_name)?;
        abi::emit_call_label(ctx.emitter, "__rt_mixed_unbox");
        match target.arch {
            Arch::AArch64 => {
                ctx.emitter.instruction("cmp x0, #1");                          // only a string names a class
                ctx.emitter.instruction(&format!("b.ne {by_value}"));           // anything else binds by value
                ctx.emitter.instruction("mov x0, x1");                          // class name pointer
                ctx.emitter.instruction("mov x1, x2");                          // class name length
            }
            Arch::X86_64 => {
                ctx.emitter.instruction("cmp rax, 1");                          // only a string names a class
                ctx.emitter.instruction(&format!("jne {by_value}"));            // anything else binds by value
                ctx.emitter.instruction("mov rsi, rdx");                        // class name length (rdi holds the pointer)
            }
        }
    }
    abi::emit_symbol_address(ctx.emitter, abi::int_arg_reg_name(target, 2), &table);
    let mask = dynamic_new_index_slots(classes.len()) - 1;
    abi::emit_load_int_immediate(ctx.emitter, abi::int_arg_reg_name(target, 3), mask as i64);
    abi::emit_call_label(ctx.emitter, "__rt_dynamic_new_lookup");
    abi::emit_branch_if_int_result_zero(ctx.emitter, &by_value);
    abi::emit_load_int_immediate(ctx.emitter, result_reg, 1);
    abi::emit_jump(ctx.emitter, &done);
    ctx.emitter.label(&by_value);
    abi::emit_load_int_immediate(ctx.emitter, result_reg, 0);
    ctx.emitter.label(&done);
    store_if_result(ctx, inst)
}
