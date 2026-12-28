//! Purpose:
//! Collects compiled class-like activation overlays for native runtime metadata.
//!
//! Called from:
//! - The module-level codegen that emits the class-like activation registry.
//!
//! Key details:
//! - Names are sorted PHP lookup keys; compiler-injected declarations (dummy span) are skipped
//!   because they keep their always-active runtime behaviour.

use std::collections::BTreeSet;

use crate::codegen_support::runtime::ClassLikeRaise;
use crate::ir::{Immediate, Module};
use crate::names::php_symbol_key;
use crate::parser::ast::ClassLikeKind;
use crate::span::Span;

/// Activation state of a name `opcache.preload` declared: a request that includes its file again
/// declares nothing, as in php. The other raised states are 1 (declared) and 2 (bound early, its
/// statement still to run).
pub(super) const PRELOADED_DECLARATION: i64 = 3;

/// Sorted PHP lookup keys whose interface metadata requires a runtime binding.
#[derive(Debug, Default)]
pub(super) struct ActivationRegistryNames {
    pub(super) interfaces: Vec<String>,
}

/// Collects the sorted lookup keys of every interface and class-like whose metadata needs a
/// runtime activation binding, from source spans that survive dead-code elimination.
pub(super) fn collect_activation_registry_names(module: &Module) -> ActivationRegistryNames {
    // Memoized: asked once the bodies were released, answered before (`precompute_body_facts`).
    let interfaces = module.scan_memo("classlike_activation::registry_names", || {
        scan_activation_registry_interfaces(module)
    });
    ActivationRegistryNames { interfaces: (*interfaces).clone() }
}

/// Walks the module for [`collect_activation_registry_names`].
fn scan_activation_registry_interfaces(module: &Module) -> Vec<String> {
    let mut interfaces = BTreeSet::new();
    // Source spans are retained after AST/EIR dead-code elimination. A
    // declaration after `throw` still needs an inactive cell; otherwise an
    // existence query falls back to immutable metadata and mistakes discovery
    // for PHP activation. Compiler-injected interfaces deliberately use the
    // dummy span and retain their always-active runtime behavior.
    for (name, info) in &module.interface_infos {
        if info.declaration_span == Span::dummy() {
            continue;
        }
        let key = php_symbol_key(name.trim_start_matches('\\'));
        interfaces.insert(key);
    }
    for event in activation_events(module).iter() {
        if event.kind == ClassLikeKind::Interface {
            interfaces.insert(php_symbol_key(&event.name));
        }
    }
    interfaces.into_iter().collect()
}

/// One `ClassLikeActivation` instruction of the module: the source that declares the class-like,
/// its kind, and its name.
#[derive(Debug, Clone)]
pub(super) struct ActivationEvent {
    pub(super) source: crate::ir::SourceId,
    pub(super) kind: ClassLikeKind,
    pub(super) name: String,
}

/// Every activation event of every body, in table order, scanned once (the bodies are gone by the
/// time the final passes ask; `precompute_body_facts` answers it first).
pub(super) fn activation_events(module: &Module) -> std::sync::Arc<Vec<ActivationEvent>> {
    module.scan_memo("classlike_activation::events", || {
        let mut events = Vec::new();
        for function in module.scan_bodies("classlike_activation::events") {
            for instruction in &function.instructions {
                let Some(Immediate::ClassLikeActivation(activation)) = &instruction.immediate else {
                    continue;
                };
                let Some(name) = module.data.strings.get(activation.name.as_raw() as usize) else {
                    continue;
                };
                events.push(ActivationEvent {
                    source: activation.source,
                    kind: activation.kind,
                    name: name.clone(),
                });
            }
        }
        events
    })
}

/// The (kind, lookup key) pairs that carry an activation event anywhere in the module, memoized.
pub(super) fn activation_keys(
    module: &Module,
) -> std::sync::Arc<std::collections::HashSet<(ClassLikeKind, String)>> {
    module.scan_memo("classlike_activation::keys", || {
        activation_events(module)
            .iter()
            .map(|event| (event.kind, php_symbol_key(event.name.trim_start_matches('\\'))))
            .chain(module.declared_activations.iter().cloned())
            .collect()
    })
}

/// The request-local cell of a class, trait, enum or function whose declaration an activation
/// event raises, or `None` when the name has no event (it is active from the start, or unknown).
///
/// `name` is the name as asked; the lookup is case-insensitive and ignores a leading `\`.
pub(super) fn activation_cell(module: &Module, kind: ClassLikeKind, name: &str) -> Option<String> {
    let key = php_symbol_key(name.trim_start_matches('\\'));
    activation_keys(module)
        .contains(&(kind, key))
        .then(|| crate::names::classlike_activation_symbol(kind, name))
}

/// The request-local cell of an anonymous class php declares only when its `new class` runs, or
/// `None` for any other class and in a program that never lists its classes.
///
/// php links a class without parent, interface or trait while it compiles the file, and lists it
/// from there. One that has any is bound by `ZEND_DECLARE_ANON_CLASS`: until then
/// `get_declared_classes()` leaves it out, and it takes its place in source order afterwards, so
/// the cell holds a plain 1 and no declaration rank.
pub(super) fn anonymous_declaration_cell(module: &Module, name: &str) -> Option<String> {
    if !crate::parser::is_anonymous_class_name(name)
        || !super::frame::module_calls_runtime_fn(module, |id| *id == crate::ir::RuntimeFnId::GetDeclaredClasses)
    {
        return None;
    }
    let info = module.class_infos.get(name)?;
    (info.parent.is_some() || !info.interfaces.is_empty() || !info.used_traits.is_empty())
        .then(|| crate::names::classlike_activation_symbol(ClassLikeKind::Class, name))
}

/// The cells of every anonymous class [`anonymous_declaration_cell`] answers for, which a web
/// request leaves clear for the next one.
pub(super) fn anonymous_declaration_cells(module: &Module) -> Vec<String> {
    module.class_infos.keys().filter_map(|name| anonymous_declaration_cell(module, name)).collect()
}

/// Raises an activation cell that is still clear, giving it the next declaration rank
/// (`__rt_classlike_raise`); a raised one keeps its state and rank.
pub(super) fn emit_raise_cell(emitter: &mut crate::codegen_support::emit::Emitter, cell: &str) {
    emit_raise_cell_as(emitter, cell, ClassLikeRaise::Declared);
}

/// Raises an activation cell from a site of the given kind.
pub(super) fn emit_raise_cell_as(
    emitter: &mut crate::codegen_support::emit::Emitter,
    cell: &str,
    kind: ClassLikeRaise,
) {
    use crate::codegen_support::abi;
    let address = abi::temp_int_reg(emitter.target);
    abi::emit_symbol_address(emitter, address, cell);
    abi::emit_call_label(emitter, kind.symbol());
}

/// Activation cells raised when `kind`/`name` is declared: its own cell followed by the cells
/// of every ancestor PHP must load to bind it (parent classes, implemented or extended
/// interfaces, and used traits, transitively), deduplicated.
///
/// The order is the one php's class table gets: a file's class is listed before the parent its
/// binding loads, then come the parent's own ancestors, the traits and the interfaces.
///
/// PHP resolves the whole inheritance chain when it binds a class declaration, so an autoloaded
/// subclass makes every ancestor `class_exists(..., false)`. Compiled classes link statically
/// and never run that autoload, so the runtime include that raises the subclass's cell must raise
/// its ancestors' cells with it. Names without an activation event (intrinsics, entry
/// declarations) contribute no cell.
pub(super) fn activation_closure_cells(
    module: &Module,
    kind: ClassLikeKind,
    name: &str,
) -> Vec<String> {
    let mut cells = Vec::new();
    let mut visited: std::collections::HashSet<(u8, String)> = std::collections::HashSet::default();
    let mut pending = vec![(kind, name.trim_start_matches('\\').to_string())];
    while let Some((kind, name)) = pending.pop() {
        let mut queue: Vec<(ClassLikeKind, String)> = Vec::new();
        let key = php_symbol_key(&name);
        let rank = match kind {
            ClassLikeKind::Class => 0,
            ClassLikeKind::Interface => 1,
            ClassLikeKind::Trait => 2,
            ClassLikeKind::Enum => 3,
            ClassLikeKind::Function => 4,
        };
        if !visited.insert((rank, key.clone())) {
            continue;
        }
        // A class carried only to answer existence probes is loaded through its own flag.
        let load_flag = module
            .deferred_class_loads
            .contains(&key)
            .then(|| super::source_units::deferred_class_symbol(&key));
        for cell in activation_cell(module, kind, &name).into_iter().chain(load_flag) {
            if !cells.contains(&cell) {
                cells.push(cell);
            }
        }
        match kind {
            ClassLikeKind::Class | ClassLikeKind::Enum => {
                if let Some((_, info)) = module.class_info_by_key(&key) {
                    if let Some(parent) = &info.parent {
                        queue.push((ClassLikeKind::Class, parent.clone()));
                    }
                    for used in &info.used_traits {
                        queue.push((ClassLikeKind::Trait, used.clone()));
                    }
                    for interface in &info.declared_interfaces {
                        queue.push((ClassLikeKind::Interface, interface.clone()));
                    }
                    for interface in &info.interfaces {
                        queue.push((ClassLikeKind::Interface, interface.clone()));
                    }
                }
            }
            ClassLikeKind::Interface => {
                if let Some((_, info)) = module.interface_info_by_key(&key) {
                    for parent in &info.parents {
                        queue.push((ClassLikeKind::Interface, parent.clone()));
                    }
                }
            }
            ClassLikeKind::Trait => {
                let uses = module.declared_trait_uses.iter().find_map(|(trait_name, uses)| {
                    (php_symbol_key(trait_name.trim_start_matches('\\')) == key).then_some(uses)
                });
                if let Some(uses) = uses {
                    for used in uses {
                        queue.push((ClassLikeKind::Trait, used.clone()));
                    }
                }
            }
            ClassLikeKind::Function => {}
        }
        // The last one pushed is visited first, so the ancestors go in backwards.
        pending.extend(queue.into_iter().rev());
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Builder, Function, IrType, Op, Ownership, SourceCatalog, SourceId, Terminator};
    use crate::span::Span;
    use crate::types::PhpType;

    /// Checks the registry names are case-folded, deduplicated and filtered by declaration kind.
    #[test]
    fn activation_overlay_names_are_folded_deduplicated_and_kind_filtered() {
        let catalog = SourceCatalog::from_units([crate::resolver::SourceUnit {
            canonical_path: "/unit.php".into(), mode: crate::source::SourceMode::Php, source: "<?php".into(),
        }]).unwrap();
        let mut module = Module::with_source_catalog(crate::codegen::platform::Target::detect_host(), catalog);
        let interface = module.data.intern_string("Scope\\Probe");
        let class = module.data.intern_string("Scope\\ProbeClass");
        let mut function = Function::new("main".into(), IrType::Void, PhpType::Void);
        let mut builder = Builder::new(&mut function);
        let entry = builder.create_named_block("entry", vec![]);
        builder.set_entry(entry);
        builder.position_at_end(entry);
        for (kind, name) in [(ClassLikeKind::Interface, interface), (ClassLikeKind::Interface, interface), (ClassLikeKind::Class, class)] {
            builder.emit(Op::ClassLikeActivate, vec![], Some(Immediate::class_like_activation(
                SourceId::from_raw(0), Span::dummy(), kind, name,
            )), IrType::Void, PhpType::Void, Ownership::NonHeap);
        }
        builder.terminate(Terminator::Return { value: None });
        module.add_function(function);
        assert_eq!(collect_activation_registry_names(&module).interfaces, ["scope\\probe"]);
    }
}
