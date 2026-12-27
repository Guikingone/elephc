//! Purpose:
//! Lowers the internal `__elephc_array_element_ref_cell(array, key)` builtin that backs
//! `ReflectionReference::fromArrayElement()`.
//!
//! Called from:
//! - `crate::codegen::lower_inst::runtime_functions` through `RuntimeFnId::ElephcArrayElementRefCell`.
//!
//! Key details:
//! - Both operands are boxed Mixed values; the work happens in `__rt_array_element_ref_probe`,
//!   which borrows them and answers `-1` (absent), `0` (not a live reference) or the cell address.
//! - The result is a plain integer, so nothing is owned or released by this lowering.

use crate::codegen::abi;
use crate::codegen::context::FunctionContext;
use crate::codegen::platform::Arch;
use crate::codegen::{CodegenIrError, Result};
use crate::ir::Instruction;
use crate::types::PhpType;

use super::{ensure_arg_count, expect_operand, store_if_result};

/// Lowers `__elephc_array_element_ref_cell($array, $key)` into a call of the runtime probe.
pub(crate) fn lower_array_element_ref_cell(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
) -> Result<()> {
    ensure_arg_count(inst, "__elephc_array_element_ref_cell", 2)?;
    let array = expect_operand(inst, 0)?;
    let key = expect_operand(inst, 1)?;
    let key_ty = ctx.value_php_type(key)?.codegen_repr();
    if !matches!(key_ty, PhpType::Mixed | PhpType::Union(_)) {
        return Err(CodegenIrError::unsupported(format!(
            "__elephc_array_element_ref_cell key of PHP type {key_ty:?}"
        )));
    }
    // A statically typed array operand is the raw container pointer; a boxed one is unboxed by the probe.
    let routine = match ctx.value_php_type(array)?.codegen_repr() {
        PhpType::Array(_) | PhpType::AssocArray { .. } => "__rt_array_element_ref_probe_raw",
        PhpType::Mixed | PhpType::Union(_) => "__rt_array_element_ref_probe",
        other => {
            return Err(CodegenIrError::unsupported(format!(
                "__elephc_array_element_ref_cell array of PHP type {other:?}"
            )))
        }
    };
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            ctx.load_value_to_reg(key, "x1")?;
            abi::emit_push_reg_pair(ctx.emitter, "x1", "x1");
            ctx.load_value_to_reg(array, "x0")?;
            abi::emit_pop_reg_pair(ctx.emitter, "x1", "x9");
        }
        Arch::X86_64 => {
            ctx.load_value_to_reg(key, "rsi")?;
            abi::emit_push_reg_pair(ctx.emitter, "rsi", "rsi");
            ctx.load_value_to_reg(array, "rdi")?;
            abi::emit_pop_reg_pair(ctx.emitter, "rsi", "r9");
        }
    }
    abi::emit_call_label(ctx.emitter, routine);
    store_if_result(ctx, inst)
}
