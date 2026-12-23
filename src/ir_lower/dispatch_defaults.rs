//! Purpose:
//! Lists the parameter defaults a runtime-dispatched method call must evaluate at run time, so
//! each gets a zero-argument helper the dispatch ladder calls for the omitted argument.
//!
//! Called from:
//! - `crate::ir_lower::function::lower_eval_native_default_helpers()`.
//!
//! Key details:
//! - Only methods some call names are considered, and only the parameters the shortest such call
//!   leaves out. Literal defaults are staged by the dispatch itself and need no helper.

use crate::codegen::stageable_defaults::{
    literalize_default, omitted_default_is_materializable, param_default_helper_name,
};
use crate::ir::{Immediate, Module, Op};
use crate::names::php_symbol_key;
use crate::parser::ast::Expr;
use crate::types::PhpType;

/// The helpers to lower: name, declaring class, default expression and the parameter's type.
pub(crate) fn param_default_specs(module: &Module) -> Vec<(String, Option<String>, Expr, PhpType)> {
    // The fewest operands (receiver included) any call passes to each method name.
    let mut fewest = crate::fast_hash::FastMap::<String, usize>::default();
    for function in super::program::all_lowered_functions(module) {
        for instruction in &function.instructions {
            if !matches!(instruction.op, Op::MethodCall | Op::NullsafeMethodCall) {
                continue;
            }
            let Some(Immediate::Data(data)) = instruction.immediate else { continue };
            let Some(name) = module.data.strings.get(data.as_raw() as usize) else { continue };
            let count = instruction.operands.len();
            fewest
                .entry(php_symbol_key(name))
                .and_modify(|fewest| *fewest = (*fewest).min(count))
                .or_insert(count);
        }
    }
    let mut classes = module.class_infos.iter().collect::<Vec<_>>();
    classes.sort_by_key(|(_, info)| info.class_id);
    let mut specs = Vec::new();
    for (class_name, class_info) in classes {
        let mut methods = class_info.methods.iter().collect::<Vec<_>>();
        methods.sort_by_key(|(name, _)| name.as_str());
        for (method_key, signature) in methods {
            let Some(&operands) = fewest.get(method_key) else { continue };
            // An inherited method is evaluated once, by the helper of the class declaring it.
            if class_info.method_impl_classes.get(method_key).is_some_and(|owner| owner != class_name) {
                continue;
            }
            for (index, default) in signature.defaults.iter().enumerate().skip(operands.saturating_sub(1)) {
                let Some(default) = default else { continue };
                if signature.ref_params.get(index).copied().unwrap_or(false) {
                    continue;
                }
                let param_ty = &signature.params[index].1;
                let literal = literalize_default(module, class_name, Some(default));
                if omitted_default_is_materializable(literal.as_ref(), param_ty) {
                    continue;
                }
                specs.push((
                    param_default_helper_name(class_info.class_id, method_key, index),
                    Some(class_name.clone()),
                    default.clone(),
                    param_ty.clone(),
                ));
            }
        }
    }
    specs
}
