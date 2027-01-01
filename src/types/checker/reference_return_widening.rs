//! Purpose:
//! Gives a by-reference function and the typed property it returns one payload representation.
//!
//! Called from:
//! - `Checker` statement checking, which records `function &f(): int { return $this->p; }`.
//! - `crate::types::checker::apply_reference_property_promotions`, before the promotions run.
//!
//! Key details:
//! - The caller reads the returned cell with the function's result representation, and the cell is
//!   the property's own storage: when a `?int &` parameter elsewhere boxed that storage, the result
//!   of every by-reference method sharing the contract becomes boxed too. A typed property handed
//!   out through a `mixed` result is boxed the same way.
//! - PHP-visible types do not move: the cell keeps the property's declaration, which refuses a
//!   value of another type, and reflection reads the written declarations.

use super::Checker;
use crate::names::php_symbol_key;
use crate::types::{ClassInfo, FunctionSig, PhpType};
use std::collections::BTreeSet;

/// One `return $object->property;` of a by-reference function or method.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReferenceReturnPlace {
    /// The class of the method, or `None` for a plain function.
    pub class: Option<String>,
    /// The function name, or the method's case-insensitive key.
    pub function: String,
    /// The statically known class of the receiver.
    pub property_class: String,
    pub property: String,
}

impl Checker {
    /// Records the property a by-reference function or method returns, outside closures.
    pub(super) fn record_reference_return_place(&mut self, property_class: &str, property: &str) {
        if self.closure_depth > 0 {
            return;
        }
        let (class, function) = match (&self.current_class, &self.current_method, &self.current_function) {
            (Some(class), Some(method), _) => (Some(class.clone()), php_symbol_key(method)),
            (_, _, Some(function)) => (None, function.clone()),
            _ => return,
        };
        self.reference_return_places.insert(ReferenceReturnPlace {
            class,
            function,
            property_class: property_class.to_string(),
            property: property.to_string(),
        });
    }

    /// Boxes both sides of every recorded return whose property and result differ in storage.
    ///
    /// Widening one method widens the whole contract it belongs to, which can leave another
    /// implementation's property behind, so the records are revisited until nothing changes.
    pub(super) fn unify_reference_return_storage(&mut self) {
        let places = std::mem::take(&mut self.reference_return_places);
        loop {
            let mut changed = false;
            for place in &places {
                let Some(slot) = self.reference_return_slot_type(place) else { continue };
                let Some(result) = self.reference_return_signature(place)
                    .filter(|sig| sig.by_ref_return)
                    .map(|sig| sig.return_type.clone())
                else { continue };
                if slot.reference_payload_compatible(&result) {
                    continue;
                }
                if slot.codegen_repr() != PhpType::Mixed {
                    self.box_reference_shared_property(&place.property_class, &place.property);
                    // A slot the widening leaves alone keeps the lowering's own diagnostic.
                    if self.reference_return_slot_type(place)
                        .is_none_or(|slot| slot.codegen_repr() != PhpType::Mixed)
                    {
                        continue;
                    }
                    changed = true;
                }
                if result.codegen_repr() != PhpType::Mixed {
                    self.box_reference_result(place);
                    changed = true;
                }
            }
            if !changed {
                return;
            }
        }
    }

    /// Returns the storage type of the property slot a recorded return hands out.
    fn reference_return_slot_type(&self, place: &ReferenceReturnPlace) -> Option<PhpType> {
        let info = self.classes.get(&place.property_class).filter(|info| !info.is_internal)?;
        let slot = info.visible_property_index(&place.property)?;
        info.properties.get(slot).map(|(_, ty)| ty.clone())
    }

    /// Returns the signature of the function a recorded return belongs to.
    fn reference_return_signature(&self, place: &ReferenceReturnPlace) -> Option<&FunctionSig> {
        match &place.class {
            Some(class) => self.classes.get(class).and_then(|info| {
                info.methods.get(&place.function).or_else(|| info.static_methods.get(&place.function))
            }),
            None => self.functions.get(&place.function),
        }
    }

    /// Makes the result of a by-reference function boxed, for every class sharing the method.
    fn box_reference_result(&mut self, place: &ReferenceReturnPlace) {
        let Some(class) = &place.class else {
            if let Some(sig) = self.functions.get_mut(&place.function) {
                sig.return_type = PhpType::Mixed;
            }
            return;
        };
        let method = &place.function;
        let declares = |info: &ClassInfo| {
            info.methods.contains_key(method) || info.static_methods.contains_key(method)
        };
        // Classes joined through a parent or an interface that carries the method dispatch it
        // through one signature.
        let mut related: BTreeSet<String> = BTreeSet::from([class.clone()]);
        let mut contracts: BTreeSet<String> = BTreeSet::new();
        loop {
            let before = related.len() + contracts.len();
            for (name, info) in self.classes.iter().filter(|(_, info)| declares(info)) {
                let parent = info.parent.as_ref()
                    .filter(|parent| self.classes.get(*parent).is_some_and(declares));
                if related.contains(name) || parent.is_some_and(|parent| related.contains(parent))
                    || info.interfaces.iter().any(|interface| contracts.contains(interface))
                {
                    related.insert(name.clone());
                    related.extend(parent.cloned());
                    contracts.extend(info.interfaces.iter().filter(|interface| {
                        self.interfaces.get(*interface).is_some_and(|contract| {
                            contract.methods.contains_key(method)
                                || contract.static_methods.contains_key(method)
                        })
                    }).cloned());
                }
            }
            if related.len() + contracts.len() == before {
                break;
            }
        }
        let widen = |sig: Option<&mut FunctionSig>| {
            if let Some(sig) = sig.filter(|sig| sig.by_ref_return) {
                sig.return_type = PhpType::Mixed;
            }
        };
        for name in related {
            let Some(info) = self.classes.get_mut(&name) else { continue };
            widen(info.methods.get_mut(method));
            widen(info.static_methods.get_mut(method));
        }
        for name in contracts {
            let Some(info) = self.interfaces.get_mut(&name) else { continue };
            widen(info.methods.get_mut(method));
            widen(info.static_methods.get_mut(method));
        }
    }
}
