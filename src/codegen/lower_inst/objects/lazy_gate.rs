//! Purpose:
//! Initializes a lazy object before a property instruction reads or writes its slots.
//!
//! Called from:
//! - `crate::codegen::lower_inst::lower_instruction()`, before the instruction itself.
//!
//! Key details:
//! - Only a program that can make an object lazy carries the test, which is known by the presence
//!   of the prelude function the runtime calls (`crate::lazy_object_prelude::TOUCH`).
//! - The test is one load and one bit branch; everything else is behind it. It runs BEFORE the
//!   instruction because a property instruction keeps the slot address across its own calls.
//! - No value lives in a caller-saved register across an object property instruction
//!   (`crate::ir_passes::clobber`), so the call needs no spill.
//! - php never makes an instance of an internal class, or of a class extending one, lazy: a
//!   receiver of such a static type takes no test.

use super::*;
use crate::ir::Op as IrOp;

/// The name an access is reported under.
enum AccessName {
    Static(String),
    Runtime(ValueId),
}

/// Emits the initialization test of a property instruction, nothing for any other.
pub(in crate::codegen::lower_inst) fn emit_lazy_object_gate(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
) -> Result<()> {
    if !inst.op.accesses_object_properties() {
        return Ok(());
    }
    if !ctx.module.has_function_named(crate::lazy_object_prelude::TOUCH) {
        return Ok(());
    }
    let named_at_run_time = matches!(
        inst.op,
        IrOp::DynamicPropGet | IrOp::DynamicPropSet | IrOp::DynamicPropUnset | IrOp::DynamicPropRefCell
    );
    let name = if named_at_run_time {
        let value = expect_operand(inst, 1)?;
        if ctx.value_php_type(value)?.codegen_repr() == PhpType::Str {
            match const_string_operand(ctx, value)? {
                Some(literal) => AccessName::Static(literal.to_string()),
                None => AccessName::Runtime(value),
            }
        } else {
            AccessName::Static(String::new())
        }
    } else {
        match inst.immediate {
            Some(Immediate::Data(data) | Immediate::PropNotUnset(data)) => AccessName::Static(
                ctx.module
                    .data
                    .strings
                    .get(data.as_raw() as usize)
                    .ok_or_else(|| CodegenIrError::missing_entry("data string", data.as_raw()))?
                    .clone(),
            ),
            Some(Immediate::ReflectionPropertyRef { class, property }) => AccessName::Static(
                ctx.module
                    .class_infos
                    .values()
                    .find(|info| info.class_id == u64::from(class))
                    .and_then(|info| info.properties.get(property as usize))
                    .map(|(name, _)| name.clone())
                    .unwrap_or_default(),
            ),
            // A property initializer fills the slots of an object under construction.
            _ => return Ok(()),
        }
    };
    let name = match name {
        AccessName::Static(name) => AccessName::Static(scoped_name(ctx, name)),
        runtime => runtime,
    };
    let object = expect_operand(inst, 0)?;
    emit_gate(ctx, object, &name)
}

/// Spells `name` as the `(array)` key of the private property the accessing class declares, so
/// two slots of one name are told apart. An object without that slot falls back to the bare name.
fn scoped_name(ctx: &FunctionContext<'_>, name: String) -> String {
    let Some((class, info)) = ctx
        .lexical_class()
        .map(|class| class.trim_start_matches('\\'))
        .and_then(|class| ctx.module.class_infos.get_key_value(class))
    else {
        return name;
    };
    let private = matches!(info.property_visibilities.get(&name), Some(crate::parser::ast::Visibility::Private))
        && info.property_declaring_classes.get(&name).is_some_and(|owner| owner == class);
    if private { format!("\0{class}\0{name}") } else { name }
}

/// Initializes a lazy object before it is cloned, as php does.
pub(in crate::codegen::lower_inst) fn emit_lazy_clone_gate(ctx: &mut FunctionContext<'_>, object: ValueId) -> Result<()> {
    if !ctx.module.has_function_named(crate::lazy_object_prelude::TOUCH) {
        return Ok(());
    }
    emit_gate(ctx, object, &AccessName::Static(String::new()))
}

/// Emits the test and the initialization of `object`, accessed as `name`.
fn emit_gate(ctx: &mut FunctionContext<'_>, object: ValueId, name: &AccessName) -> Result<()> {
    let object_type = ctx.value_php_type(object)?.codegen_repr();
    let boxed = match &object_type {
        PhpType::Object(class) => {
            if is_internal_class(class) {
                return Ok(());
            }
            false
        }
        PhpType::Mixed | PhpType::Union(_) => true,
        _ => return Ok(()),
    };
    let ready = ctx.next_label("lazy_ready");
    let object_reg = abi::int_arg_reg_name(ctx.emitter.target, 0);
    if boxed {
        let result = abi::int_result_reg(ctx.emitter);
        ctx.load_value_to_reg(object, result)?;
        abi::emit_call_label(ctx.emitter, "__rt_lazy_boxed_object");
        abi::emit_branch_if_int_result_zero(ctx.emitter, &ready);
        abi::emit_reg_move(ctx.emitter, object_reg, result);
    } else {
        ctx.load_value_to_reg(object, object_reg)?;
        let scratch = abi::secondary_scratch_reg(ctx.emitter);
        crate::codegen::sentinels::emit_branch_if_null_container(ctx.emitter, object_reg, scratch, &ready);
        crate::codegen_support::runtime::emit_branch_unless_lazy(ctx.emitter, object_reg, &ready);
    }
    let name_ptr = abi::int_arg_reg_name(ctx.emitter.target, 1);
    let name_len = abi::int_arg_reg_name(ctx.emitter.target, 2);
    match name {
        AccessName::Static(text) => {
            let (label, len) = ctx.data.add_string(text.as_bytes());
            abi::emit_symbol_address(ctx.emitter, name_ptr, &label);
            abi::emit_load_int_immediate(ctx.emitter, name_len, len as i64);
        }
        AccessName::Runtime(value) => ctx.load_string_value_to_regs(*value, name_ptr, name_len)?,
    }
    abi::emit_call_label(ctx.emitter, "__rt_lazy_touch");
    ctx.emitter.label(&ready);
    Ok(())
}

/// Whether `class` is one php implements itself, `stdClass` (which php can make lazy) apart.
fn is_internal_class(class: &str) -> bool {
    let class = class.trim_start_matches('\\');
    !class.is_empty()
        && !class.eq_ignore_ascii_case("stdClass")
        && elephc_builtin_contract::lookup_class(class).is_some()
}
