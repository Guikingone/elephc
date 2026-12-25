//! Purpose:
//! Finds class metadata referenced by object factories, lookup builtins, registrations, and scoped constants.
//!
//! Called from:
//! - `super::classes::runtime_referenced_class_names()` and interface selection.
//!
//! Key details:
//! - Interprets typed runtime targets and EIR immediates without broadening dynamic lookup metadata.

use super::*;

/// Returns class-name data entries attached to runtime object metadata opcodes.
fn scan_referenced_class_data_names(module: &Module) -> HashSet<String> {
    let mut names = HashSet::default();
    for function in module.scan_bodies("runtime_metadata/dynamic_references.rs#1")
    {
        for inst in &function.instructions {
            match inst.op {
                Op::ObjectNew => {}
                Op::InstanceOf if instance_of_value_needs_runtime_metadata(function, inst) => {}
                Op::InstanceOf => continue,
                _ => continue,
            }
            let Some(Immediate::Data(data)) = inst.immediate else {
                continue;
            };
            if let Some(name) = module.data.class_names.get(data.as_raw() as usize) {
                names.insert(name.clone());
            }
        }
    }
    names
}

/// Returns class metadata needed by dynamic object factories.
fn scan_referenced_dynamic_object_new_class_names(module: &Module) -> HashSet<String> {
    let mut names = HashSet::default();
    for function in module.scan_bodies("runtime_metadata/dynamic_references.rs#2")
    {
        for inst in &function.instructions {
            if matches!(
                inst.op,
                Op::DynamicObjectNewMixed | Op::DynamicObjectNewWithoutConstructorMixed
            ) {
                names.extend(
                    module
                        .class_infos
                        .keys()
                        .filter(|class_name| is_dynamic_new_mixed_metadata_candidate(class_name))
                        .cloned(),
                );
                continue;
            }
            if !matches!(inst.op, Op::DynamicObjectNew) {
                continue;
            }
            let Some((fallback_class, required_parent)) =
                dynamic_object_new_metadata_names(module, inst)
            else {
                continue;
            };
            names.insert(fallback_class.to_string());
            names.insert(required_parent.to_string());
            for class_name in module.class_infos.keys() {
                if is_same_or_descendant(module, class_name, required_parent) {
                    names.insert(class_name.clone());
                }
            }
        }
    }
    names
}

/// Returns true when generic `new $class` can emit static metadata for this class.
pub(in crate::codegen) fn is_dynamic_new_mixed_metadata_candidate(class_name: &str) -> bool {
    if class_name.starts_with("__Elephc") {
        return false;
    }
    if supported_dynamic_new_builtin_class_name(class_name) {
        return true;
    }
    !known_dynamic_new_builtin_class_name(class_name)
}

/// Returns true for builtin classes with safe static allocation paths in generic dynamic new.
pub(in crate::codegen) fn supported_dynamic_new_builtin_class_name(class_name: &str) -> bool {
    matches!(
        php_symbol_key(class_name.trim_start_matches('\\')).as_str(),
        "arrayiterator"
            | "arrayobject"
            | "badfunctioncallexception"
            | "badmethodcallexception"
            | "callbackfilteriterator"
            | "domainexception"
            | "error"
            | "exception"
            | "fiber"
            | "fibererror"
            | "invalidargumentexception"
            | "iteratoriterator"
            | "jsonexception"
            | "lengthexception"
            | "logicexception"
            | "outofboundsexception"
            | "outofrangeexception"
            | "overflowexception"
            | "rangeexception"
            | "recursivecallbackfilteriterator"
            | "appenditerator"
            | "cachingiterator"
            | "emptyiterator"
            | "infiniteiterator"
            | "limititerator"
            | "multipleiterator"
            | "norewinditerator"
            | "recursivearrayiterator"
            | "recursiveiteratoriterator"
            | "splmaxheap"
            | "splminheap"
            | "splobjectstorage"
            | "splpriorityqueue"
            | "reflectionclass"
            | "reflectionmethod"
            | "reflectionproperty"
            | "runtimeexception"
            | "spldoublylinkedlist"
            | "splfixedarray"
            | "splqueue"
            | "splstack"
            | "typeerror"
            | "underflowexception"
            | "unexpectedvalueexception"
            | "valueerror"
            | "stdclass"
    )
}

/// Returns true for builtin classes that generic dynamic new must not treat as user classes.
pub(in crate::codegen) fn known_dynamic_new_builtin_class_name(class_name: &str) -> bool {
    matches!(
        php_symbol_key(class_name.trim_start_matches('\\')).as_str(),
        "appenditerator"
            | "arrayiterator"
            | "arrayobject"
            | "badfunctioncallexception"
            | "badmethodcallexception"
            | "cachingiterator"
            | "callbackfilteriterator"
            | "directoryiterator"
            | "domainexception"
            | "emptyiterator"
            | "error"
            | "exception"
            | "fiber"
            | "fibererror"
            | "filesystemiterator"
            | "filteriterator"
            | "generator"
            | "globiterator"
            | "infiniteiterator"
            | "internaliterator"
            | "invalidargumentexception"
            | "iteratoriterator"
            | "jsonexception"
            | "lengthexception"
            | "limititerator"
            | "logicexception"
            | "multipleiterator"
            | "norewinditerator"
            | "outofboundsexception"
            | "outofrangeexception"
            | "overflowexception"
            | "parentiterator"
            | "phar"
            | "phardata"
            | "rangeexception"
            | "recursivearrayiterator"
            | "recursivecachingiterator"
            | "recursivecallbackfilteriterator"
            | "recursivedirectoryiterator"
            | "recursivefilteriterator"
            | "recursiveiteratoriterator"
            | "recursiveregexiterator"
            | "reflectionattribute"
            | "reflectionclass"
            | "reflectionmethod"
            | "reflectionproperty"
            | "regexiterator"
            | "runtimeexception"
            | "spldoublylinkedlist"
            | "splfileinfo"
            | "splfileobject"
            | "splfixedarray"
            | "splheap"
            | "splmaxheap"
            | "splminheap"
            | "splobjectstorage"
            | "splpriorityqueue"
            | "splqueue"
            | "splstack"
            | "spltempfileobject"
            | "typeerror"
            | "underflowexception"
            | "unexpectedvalueexception"
            | "valueerror"
            | "stdclass"
    )
}

/// Parses the fallback and required-parent names from a dynamic object factory immediate.
pub(in crate::codegen) fn dynamic_object_new_metadata_names<'a>(
    module: &'a Module,
    inst: &crate::ir::Instruction,
) -> Option<(&'a str, &'a str)> {
    let Some(Immediate::Data(data)) = inst.immediate else {
        return None;
    };
    module
        .data
        .class_names
        .get(data.as_raw() as usize)?
        .split_once('|')
        .map(|(fallback_class, required_parent)| {
            (
                fallback_class.trim_start_matches('\\'),
                required_parent.trim_start_matches('\\'),
            )
        })
}

/// Returns static class names that can feed `get_class()`/`get_parent_class()` lookups.
fn scan_referenced_class_name_lookup_builtin_names(module: &Module) -> HashSet<String> {
    let mut names = HashSet::default();
    for function in module.scan_bodies("runtime_metadata/dynamic_references.rs#3")
    {
        for inst in &function.instructions {
            if !is_class_name_lookup_builtin(inst) {
                continue;
            }
            if inst.operands.is_empty() {
                if let Some(class_name) = current_function_class(function) {
                    names.insert(class_name.to_string());
                }
                continue;
            }
            for value in &inst.operands {
                let Some(metadata) = function.value(*value) else {
                    continue;
                };
                if let PhpType::Object(class_name) = metadata.php_type.codegen_repr() {
                    names.insert(class_name.trim_start_matches('\\').to_string());
                }
            }
        }
    }
    names
}

/// Memoized: answered from the module while its bodies are live, served from the memo after.
pub(in crate::codegen) fn referenced_class_relation_class_names(module: &Module) -> HashSet<String> {
    (*module.scan_memo("dynamic_references::referenced_class_relation_class_names", || scan_referenced_class_relation_class_names(module))).clone()
}

/// Returns the classes a class-NAME subject of `is_a()` / `is_subclass_of()` must resolve.
///
/// The runtime relation reads the compiled class table, so a class nothing else references
/// would answer false. A literal target needs only the classes related to it; a runtime target
/// needs every class a dynamic `instanceof` would.
fn scan_referenced_class_relation_class_names(module: &Module) -> HashSet<String> {
    let mut targets = HashSet::default();
    let mut any_target = false;
    for function in module.scan_bodies("runtime_metadata/dynamic_references.rs#5") {
        for inst in &function.instructions {
            let exact_allowed_by_default = match typed_builtin_target(inst) {
                Some(crate::ir::RuntimeFnId::IsA) => false,
                Some(crate::ir::RuntimeFnId::IsSubclassOf) => true,
                _ => continue,
            };
            let (Some(subject), Some(target)) = (inst.operands.first(), inst.operands.get(1))
            else {
                continue;
            };
            let strings_allowed = match inst.operands.get(2) {
                Some(flag) => !is_const_false(function, *flag),
                None => exact_allowed_by_default,
            };
            let name_subject = function.value(*subject).is_some_and(|value| matches!(
                value.php_type.codegen_repr(),
                PhpType::Str | PhpType::Mixed | PhpType::Union(_)
            ));
            if !strings_allowed || !name_subject {
                continue;
            }
            match const_string_value(module, function, *target) {
                Some(target) => {
                    targets.insert(php_symbol_key(target.trim_start_matches('\\')));
                }
                None => any_target = true,
            }
        }
    }
    if any_target {
        return super::classes::dynamic_instanceof_class_names(module);
    }
    let mut names = HashSet::default();
    if targets.is_empty() {
        return names;
    }
    for name in super::classes::dynamic_instanceof_class_names(module) {
        let mut current = Some(name.as_str());
        while let Some(class_name) = current {
            let Some(info) = module.class_infos.get(class_name) else {
                break;
            };
            if targets.contains(&php_symbol_key(class_name))
                || info.interfaces.iter().any(|interface| targets.contains(&php_symbol_key(interface)))
            {
                names.insert(name.clone());
                break;
            }
            current = info.parent.as_deref();
        }
    }
    names
}

/// Returns whether `value` is the constant `false`.
fn is_const_false(function: &Function, value: crate::ir::ValueId) -> bool {
    let Some(ValueDef::Instruction { inst, .. }) = function.value(value).map(|value| value.def.clone()) else {
        return false;
    };
    function.instruction(inst).is_some_and(|inst| {
        inst.op == Op::ConstBool && matches!(inst.immediate, Some(Immediate::Bool(false)))
    })
}

/// Returns whether an instruction is a class-name lookup builtin call.
pub(in crate::codegen) fn is_class_name_lookup_builtin(inst: &crate::ir::Instruction) -> bool {
    typed_builtin_target(inst).is_some_and(|target| target.is_class_name_lookup())
}

/// Returns class names passed as literals to stream wrapper/filter registration builtins.
fn scan_referenced_stream_registration_class_names(module: &Module) -> HashSet<String> {
    let mut names = HashSet::default();
    for function in module.scan_bodies("runtime_metadata/dynamic_references.rs#4")
    {
        for inst in &function.instructions {
            if !is_stream_registration_builtin(inst)
                || inst.operands.len() < 2
            {
                continue;
            }
            if let Some(class_name) = const_string_value(module, function, inst.operands[1]) {
                names.insert(class_name.trim_start_matches('\\').to_string());
            }
        }
    }
    names
}

/// Resolves a class name against module metadata using PHP case-insensitive class rules.
pub(in crate::codegen) fn canonical_module_class_name(module: &Module, class_name: &str) -> Option<String> {
    let wanted = php_symbol_key(class_name.trim_start_matches('\\'));
    module
        .class_infos
        .keys()
        .find(|candidate| php_symbol_key(candidate.trim_start_matches('\\')) == wanted)
        .cloned()
}

/// Returns true for builtins whose literal class argument is consumed by runtime metadata.
pub(in crate::codegen) fn is_stream_registration_builtin(inst: &crate::ir::Instruction) -> bool {
    typed_builtin_target(inst).is_some_and(|target| target.is_stream_registration())
}

/// Returns the typed builtin target carried by an EIR runtime call.
pub(in crate::codegen) fn typed_builtin_target(inst: &crate::ir::Instruction) -> Option<crate::ir::RuntimeFnId> {
    match inst.immediate {
        Some(Immediate::RuntimeCall(crate::ir::RuntimeCallTarget::Function(target))) => Some(target),
        Some(Immediate::RuntimeCall(
            crate::ir::RuntimeCallTarget::ProfiledFunction { target, .. },
        )) => Some(target),
        _ => None,
    }
}

/// Returns the literal string payload produced by a `ConstStr` value.
pub(in crate::codegen) fn const_string_value<'a>(
    module: &'a Module,
    function: &'a Function,
    value: crate::ir::ValueId,
) -> Option<&'a str> {
    let value_ref = function.value(value)?;
    let ValueDef::Instruction { inst, .. } = value_ref.def else {
        return None;
    };
    let inst_ref = function.instruction(inst)?;
    if inst_ref.op != Op::ConstStr {
        return None;
    }
    let Some(Immediate::Data(data)) = inst_ref.immediate else {
        return None;
    };
    module
        .data
        .strings
        .get(data.as_raw() as usize)
        .map(String::as_str)
}

/// Returns class-like receiver names encoded in scoped constant immediates.
fn scan_referenced_scoped_constant_class_names(module: &Module) -> HashSet<String> {
    let mut names = HashSet::default();
    for function in module.scan_bodies("runtime_metadata/dynamic_references.rs#5")
    {
        for inst in &function.instructions {
            if !matches!(inst.op, Op::ScopedConstantGet) {
                continue;
            }
            let Some(Immediate::Data(data)) = inst.immediate else {
                continue;
            };
            let Some(label) = module.data.strings.get(data.as_raw() as usize) else {
                continue;
            };
            let Some((class_name, _)) = label.rsplit_once("::") else {
                continue;
            };
            names.insert(class_name.trim_start_matches('\\').to_string());
        }
    }
    names
}

/// Returns whether an `instanceof` value can reach the runtime metadata matcher.
pub(in crate::codegen) fn instance_of_value_needs_runtime_metadata(
    function: &crate::ir::Function,
    inst: &crate::ir::Instruction,
) -> bool {
    let Some(value) = inst.operands.first() else {
        return false;
    };
    function.value(*value).is_some_and(|metadata| {
        matches!(
            metadata.php_type.codegen_repr(),
            PhpType::Object(_) | PhpType::Mixed | PhpType::Union(_)
        )
    })
}

/// Memoized: answered from the module while its bodies are live, served from the memo after.
pub(in crate::codegen) fn referenced_class_data_names(module: &Module) -> HashSet<String> {
    (*module.scan_memo("dynamic_references::referenced_class_data_names", || scan_referenced_class_data_names(module))).clone()
}

/// Memoized: answered from the module while its bodies are live, served from the memo after.
pub(in crate::codegen) fn referenced_dynamic_object_new_class_names(module: &Module) -> HashSet<String> {
    (*module.scan_memo("dynamic_references::referenced_dynamic_object_new_class_names", || scan_referenced_dynamic_object_new_class_names(module))).clone()
}

/// Memoized: answered from the module while its bodies are live, served from the memo after.
pub(in crate::codegen) fn referenced_class_name_lookup_builtin_names(module: &Module) -> HashSet<String> {
    (*module.scan_memo("dynamic_references::referenced_class_name_lookup_builtin_names", || scan_referenced_class_name_lookup_builtin_names(module))).clone()
}

/// Memoized: answered from the module while its bodies are live, served from the memo after.
pub(in crate::codegen) fn referenced_stream_registration_class_names(module: &Module) -> HashSet<String> {
    (*module.scan_memo("dynamic_references::referenced_stream_registration_class_names", || scan_referenced_stream_registration_class_names(module))).clone()
}

/// Memoized: answered from the module while its bodies are live, served from the memo after.
pub(in crate::codegen) fn referenced_scoped_constant_class_names(module: &Module) -> HashSet<String> {
    (*module.scan_memo("dynamic_references::referenced_scoped_constant_class_names", || scan_referenced_scoped_constant_class_names(module))).clone()
}
