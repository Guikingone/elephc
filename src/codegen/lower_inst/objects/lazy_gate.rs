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
//! - An access to an initialized PROXY belongs to its real instance. In a module that can hold one
//!   (`crate::lazy_object_prelude::PROXY`), the gate leaves the object to work on in a frame cell
//!   and the instruction is lowered with its operand 0 living there; the operand's own home keeps
//!   the proxy, so whatever releases the operand later releases the proxy.
//! - php never makes an instance of an internal class, or of a class extending one, lazy: a
//!   receiver of such a static type takes no test.

use super::*;
use crate::codegen_support::runtime::LazyAccess;
use crate::ir::Op as IrOp;

/// The name an access is reported under.
enum AccessName {
    Static(String),
    Runtime(ValueId),
}

/// Lowers `inst` with `lower`, behind the initialization test when it accesses a property.
pub(in crate::codegen::lower_inst) fn with_lazy_object_gate(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
    lower: impl FnOnce(&mut FunctionContext<'_>) -> Result<()>,
) -> Result<()> {
    match access_name(ctx, inst)? {
        Some(name) => {
            let access = magic_access(ctx, inst.op);
            with_gate(ctx, expect_operand(inst, 0)?, &name, access, lower)
        }
        None => lower(ctx),
    }
}

/// The access php offers to a magic method before it initializes the object. Inside that very
/// method its recursion guard refuses it, so the object is initialized.
fn magic_access(ctx: &FunctionContext<'_>, op: IrOp) -> Option<LazyAccess> {
    let (access, magic) = match op {
        IrOp::PropGet | IrOp::NullsafePropGet | IrOp::DynamicPropGet => (LazyAccess::Read, "__get"),
        IrOp::PropSet | IrOp::DynamicPropSet => (LazyAccess::Write, "__set"),
        IrOp::PropIsset | IrOp::PropInitialized => (LazyAccess::Isset, "__isset"),
        IrOp::PropUnset | IrOp::DynamicPropUnset => (LazyAccess::Unset, "__unset"),
        _ => return None,
    };
    let guarded = ctx
        .function
        .name
        .rsplit_once("::")
        .is_some_and(|(_, method)| method.eq_ignore_ascii_case(magic));
    (!guarded).then_some(access)
}

/// The name `inst` accesses, `None` when it needs no initialization test.
fn access_name(ctx: &FunctionContext<'_>, inst: &Instruction) -> Result<Option<AccessName>> {
    if !inst.op.accesses_object_properties()
        || !ctx.module.has_function_named(crate::lazy_object_prelude::TOUCH)
    {
        return Ok(None);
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
            _ => return Ok(None),
        }
    };
    let name = match name {
        AccessName::Static(name) => AccessName::Static(scoped_name(ctx, name)),
        runtime => runtime,
    };
    Ok(Some(name))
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

/// Where the lowering of a clone leaves the object it made.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::codegen::lower_inst) enum CloneShape {
    /// In the home of this EIR value.
    Result(Option<ValueId>),
    /// In an owned `Mixed` box in the integer result register, zero for an uncloneable object.
    BoxInResult,
}

/// Lowers the clone of `object` with `lower`, initializing a lazy object first as php does. The
/// clone of a proxy is a proxy: `lower` clones the real instance, and the result is wrapped.
pub(in crate::codegen::lower_inst) fn with_lazy_clone(
    ctx: &mut FunctionContext<'_>,
    object: ValueId,
    shape: CloneShape,
    lower: impl FnOnce(&mut FunctionContext<'_>) -> Result<()>,
) -> Result<()> {
    if !ctx.module.has_function_named(crate::lazy_object_prelude::TOUCH) {
        return lower(ctx);
    }
    with_gate(ctx, object, &AccessName::Static(String::new()), None, lower)?;
    match ctx.lazy_receiver_offset() {
        Some(cell) if can_be_lazy(ctx, object)?.is_some() => emit_wrap_clone(ctx, object, cell, shape),
        _ => Ok(()),
    }
}

/// Makes the clone a proxy when the object cloned, in `cell`, is not `object` itself.
fn emit_wrap_clone(
    ctx: &mut FunctionContext<'_>,
    object: ValueId,
    cell: usize,
    shape: CloneShape,
) -> Result<()> {
    let clone_ty = match shape {
        CloneShape::Result(None) => return Ok(()),
        CloneShape::Result(Some(result)) => ctx.value_php_type(result)?.codegen_repr(),
        CloneShape::BoxInResult => PhpType::Mixed,
    };
    let done = ctx.next_label("lazy_clone_done");
    let plain = ctx.next_label("lazy_clone_plain");
    let result = abi::int_result_reg(ctx.emitter);
    let scratch = abi::secondary_scratch_reg(ctx.emitter);
    if shape == CloneShape::BoxInResult {
        abi::emit_push_reg(ctx.emitter, result);
    }
    let source_ty = ctx.load_value_to_result(object)?.codegen_repr();
    abi::load_at_offset(ctx.emitter, scratch, cell);
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            ctx.emitter.instruction(&format!("cmp {result}, {scratch}"));       // was the object itself cloned?
            ctx.emitter.instruction(&format!("b.eq {plain}"));                  // then the clone is complete
        }
        Arch::X86_64 => {
            ctx.emitter.instruction(&format!("cmp {result}, {scratch}"));       // was the object itself cloned?
            ctx.emitter.instruction(&format!("je {plain}"));                    // then the clone is complete
        }
    }
    // -- the proxy, then the clone of its real instance, as raw object pointers --
    let payload = match ctx.emitter.target.arch {
        Arch::AArch64 => "x1",
        Arch::X86_64 => "rdi",
    };
    if !matches!(source_ty, PhpType::Object(_)) {
        abi::emit_call_label(ctx.emitter, "__rt_mixed_unbox");
        abi::emit_reg_move(ctx.emitter, result, payload);
    }
    abi::emit_push_reg(ctx.emitter, result);
    match shape {
        CloneShape::Result(value) => {
            ctx.load_value_to_result(value.expect("a clone without a result is not wrapped"))?;
        }
        CloneShape::BoxInResult => abi::emit_load_temporary_stack_slot(ctx.emitter, result, 16),
    }
    let boxed = !matches!(clone_ty, PhpType::Object(_));
    if boxed {
        // The wrapper consumes a reference to the object, and the box is given up.
        abi::emit_push_reg(ctx.emitter, result);
        abi::emit_call_label(ctx.emitter, "__rt_mixed_unbox");
        abi::emit_reg_move(ctx.emitter, result, payload);
        abi::emit_push_reg(ctx.emitter, result);
        abi::emit_call_label(ctx.emitter, "__rt_incref");
        abi::emit_load_temporary_stack_slot(ctx.emitter, result, 16);
        abi::emit_call_label(ctx.emitter, "__rt_decref_mixed");
        abi::emit_pop_reg(ctx.emitter, result);
        abi::emit_release_temporary_stack(ctx.emitter, 16);
    }
    let first = abi::int_arg_reg_name(ctx.emitter.target, 0);
    let second = abi::int_arg_reg_name(ctx.emitter.target, 1);
    abi::emit_reg_move(ctx.emitter, second, result);
    abi::emit_pop_reg(ctx.emitter, first);
    abi::emit_call_label(ctx.emitter, "__rt_lazy_wrap_clone");
    if boxed {
        emit_box_owned_object(ctx, result, payload);
    }
    match shape {
        CloneShape::Result(value) => {
            ctx.store_result_value(value.expect("a clone without a result is not wrapped"))?;
            ctx.emitter.label(&plain);
        }
        CloneShape::BoxInResult => {
            abi::emit_release_temporary_stack(ctx.emitter, 16);
            abi::emit_jump(ctx.emitter, &done);
            ctx.emitter.label(&plain);
            abi::emit_pop_reg(ctx.emitter, result);
            ctx.emitter.label(&done);
        }
    }
    Ok(())
}

/// Boxes the owned object in the result register, whose reference moves into the box.
fn emit_box_owned_object(ctx: &mut FunctionContext<'_>, result: &str, payload: &str) {
    abi::emit_push_reg(ctx.emitter, result);
    abi::emit_reg_move(ctx.emitter, payload, result);
    abi::emit_load_int_immediate(ctx.emitter, result, 6);
    abi::emit_load_int_immediate(ctx.emitter, if payload == "x1" { "x2" } else { "rsi" }, 0);
    abi::emit_call_label(ctx.emitter, "__rt_mixed_from_value");
    abi::emit_push_reg(ctx.emitter, result);
    abi::emit_load_temporary_stack_slot(ctx.emitter, result, 16);
    abi::emit_call_label(ctx.emitter, "__rt_decref_any");
    abi::emit_pop_reg(ctx.emitter, result);
    abi::emit_release_temporary_stack(ctx.emitter, 16);
}

/// Lowers a store into the property a container was read from with `lower`, on the real instance
/// when `object` is an initialized proxy. The read has already initialized it.
pub(in crate::codegen::lower_inst) fn with_resolved_proxy(
    ctx: &mut FunctionContext<'_>,
    object: ValueId,
    lower: impl FnOnce(&mut FunctionContext<'_>) -> Result<()>,
) -> Result<()> {
    if ctx.lazy_receiver_offset().is_none() {
        return lower(ctx);
    }
    let name = AccessName::Static(crate::lazy_object_prelude::RESOLVE_ACCESS.to_string());
    with_gate(ctx, object, &name, None, lower)
}

/// Whether the static type of `object` admits a lazy object: `Some(true)` for a boxed one.
fn can_be_lazy(ctx: &FunctionContext<'_>, object: ValueId) -> Result<Option<bool>> {
    Ok(match ctx.value_php_type(object)?.codegen_repr() {
        PhpType::Object(class) if !is_internal_class(&class) => Some(false),
        PhpType::Mixed | PhpType::Union(_) => Some(true),
        _ => None,
    })
}

/// Emits the initialization test of `object`, accessed as `name`, then `lower`, which works on the
/// real instance of a proxy.
fn with_gate(
    ctx: &mut FunctionContext<'_>,
    object: ValueId,
    name: &AccessName,
    access: Option<LazyAccess>,
    lower: impl FnOnce(&mut FunctionContext<'_>) -> Result<()>,
) -> Result<()> {
    let Some(boxed) = can_be_lazy(ctx, object)? else {
        return lower(ctx);
    };
    let cell = ctx.lazy_receiver_offset();
    emit_gate(ctx, object, name, access, boxed, cell)?;
    match cell {
        Some(cell) => ctx.with_value_in_cell(object, cell, lower),
        None => lower(ctx),
    }
}

/// Emits the test and the initialization of `object`, accessed as `name`, leaving the value to
/// work on in `cell` when there is one.
fn emit_gate(
    ctx: &mut FunctionContext<'_>,
    object: ValueId,
    name: &AccessName,
    access: Option<LazyAccess>,
    boxed: bool,
    cell: Option<usize>,
) -> Result<()> {
    let ready = ctx.next_label("lazy_ready");
    let object_reg = abi::int_arg_reg_name(ctx.emitter.target, 0);
    if boxed {
        let result = abi::int_result_reg(ctx.emitter);
        ctx.load_value_to_reg(object, result)?;
        if let Some(cell) = cell {
            abi::store_at_offset(ctx.emitter, result, cell);
        }
        abi::emit_call_label(ctx.emitter, "__rt_lazy_boxed_object");
        abi::emit_branch_if_int_result_zero(ctx.emitter, &ready);
        abi::emit_reg_move(ctx.emitter, object_reg, result);
    } else {
        ctx.load_value_to_reg(object, object_reg)?;
        if let Some(cell) = cell {
            abi::store_at_offset(ctx.emitter, object_reg, cell);
        }
        let scratch = abi::secondary_scratch_reg(ctx.emitter);
        crate::codegen::sentinels::emit_branch_if_null_container(ctx.emitter, object_reg, scratch, &ready);
        crate::codegen_support::runtime::emit_branch_unless_lazy(ctx.emitter, object_reg, &ready);
    }
    if let Some(access) = access {
        let scratch = abi::secondary_scratch_reg(ctx.emitter);
        abi::emit_load_int_immediate(ctx.emitter, scratch, access as i64);
        abi::emit_store_reg_to_symbol(ctx.emitter, scratch, "_elephc_lazy_access_kind", 0);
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
    if let Some(cell) = cell {
        if boxed {
            let result = abi::int_result_reg(ctx.emitter);
            let real_box = crate::codegen_support::runtime::lazy_real_box_reg(ctx.emitter);
            abi::emit_reg_move(ctx.emitter, result, real_box);
            abi::emit_branch_if_int_result_zero(ctx.emitter, &ready);
            abi::store_at_offset(ctx.emitter, result, cell);
        } else {
            abi::store_at_offset(ctx.emitter, object_reg, cell);
        }
    }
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
