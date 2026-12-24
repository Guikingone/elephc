//! Purpose:
//! Collects the doc comments of functions and class-like members for the reflectors.
//!
//! Called from:
//! - `crate::ir_lower::program::metadata::populate_metadata()`.
//!
//! Key details:
//! - The parser records the text by declaration span and name; this pass re-keys it by the name a
//!   reflector asks with. Trait members are copied into every class or trait using the trait, a
//!   class's own member winning, aliases included, as php's flattening does.
//! - Inherited members are not copied: a reflector asks with the declaring class.

use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};
use crate::ir::{DocComments, DocMemberKind};
use crate::parser::ast::{Program, Stmt, StmtKind, TraitAdaptation, TraitUse};
use crate::parser::classlike_doc_comment;

/// One class-like declaration's trait uses, keyed by its lowercase name.
type TraitUses<'a> = HashMap<String, &'a [TraitUse]>;

/// Returns the doc comments of every documented function and member in `program`.
pub(super) fn collect_doc_comments(program: &Program) -> DocComments {
    let mut docs = DocComments::default();
    let mut uses = TraitUses::default();
    walk(program, &mut docs, &mut uses);
    let mut done = HashSet::default();
    for class in uses.keys().cloned().collect::<Vec<_>>() {
        flatten_traits(&class, &uses, &mut docs, &mut done);
    }
    docs
}

/// Lowercases a class-like name and drops a leading separator.
fn key(name: &str) -> String {
    name.trim_start_matches('\\').to_ascii_lowercase()
}

/// Records the doc comment of one trait or enum declaration.
fn classlike(docs: &mut DocComments, class: &str, span: crate::span::Span, name: &str) {
    if let Some(doc) = classlike_doc_comment(span, name) {
        docs.classlikes.insert(class.to_string(), doc);
    }
}

/// Records one member's doc comment under its class when the parser saw one.
fn member(docs: &mut DocComments, class: &str, kind: DocMemberKind, name: &str, span: crate::span::Span) {
    if let Some(doc) = classlike_doc_comment(span, name) {
        let name = match kind {
            DocMemberKind::Method => name.to_ascii_lowercase(),
            _ => name.to_string(),
        };
        docs.members.insert((class.to_string(), kind, name), doc);
    }
}

/// Visits every declaration statement, namespaces and hoisted blocks included.
fn walk<'a>(program: &'a [Stmt], docs: &mut DocComments, uses: &mut TraitUses<'a>) {
    for stmt in program {
        match &stmt.kind {
            StmtKind::FunctionDecl { name, body, .. } => {
                if let Some(doc) = classlike_doc_comment(stmt.span, name) {
                    docs.functions.insert(key(name), doc);
                }
                walk(body, docs, uses);
            }
            StmtKind::ClassDecl { name, trait_uses, properties, methods, constants, .. }
            | StmtKind::TraitDecl { name, trait_uses, properties, methods, constants, .. } => {
                let class = key(name);
                if matches!(stmt.kind, StmtKind::TraitDecl { .. }) {
                    classlike(docs, &class, stmt.span, name);
                }
                for method in methods {
                    member(docs, &class, DocMemberKind::Method, &method.name, method.span);
                }
                for property in properties {
                    member(docs, &class, DocMemberKind::Property, &property.name, property.span);
                }
                for constant in constants {
                    member(docs, &class, DocMemberKind::Constant, &constant.name, constant.span);
                }
                if !trait_uses.is_empty() {
                    uses.insert(class, trait_uses);
                }
            }
            StmtKind::InterfaceDecl { name, properties, methods, constants, .. } => {
                let class = key(name);
                for method in methods {
                    member(docs, &class, DocMemberKind::Method, &method.name, method.span);
                }
                for property in properties {
                    member(docs, &class, DocMemberKind::Property, &property.name, property.span);
                }
                for constant in constants {
                    member(docs, &class, DocMemberKind::Constant, &constant.name, constant.span);
                }
            }
            StmtKind::EnumDecl { name, cases, methods, constants, trait_uses, .. } => {
                let class = key(name);
                classlike(docs, &class, stmt.span, name);
                for case in cases {
                    member(docs, &class, DocMemberKind::Constant, &case.name, case.span);
                }
                for method in methods {
                    member(docs, &class, DocMemberKind::Method, &method.name, method.span);
                }
                for constant in constants {
                    member(docs, &class, DocMemberKind::Constant, &constant.name, constant.span);
                }
                if !trait_uses.is_empty() {
                    uses.insert(class, trait_uses);
                }
            }
            StmtKind::NamespaceBlock { body, .. } | StmtKind::Synthetic(body) => {
                walk(body, docs, uses);
            }
            StmtKind::FunctionVariantGroup { name, variants } => {
                if let Some(doc) = variants.first().and_then(|first| docs.functions.get(&key(first))) {
                    let doc = doc.clone();
                    docs.functions.entry(key(name)).or_insert(doc);
                }
            }
            _ => {}
        }
    }
}

/// Copies into `class` the doc comments of the trait members it imports, its traits first
/// flattened themselves.
fn flatten_traits(class: &str, uses: &TraitUses<'_>, docs: &mut DocComments, done: &mut HashSet<String>) {
    if !done.insert(class.to_string()) {
        return;
    }
    let Some(trait_uses) = uses.get(class) else {
        return;
    };
    let own: HashSet<(DocMemberKind, String)> = docs
        .members
        .keys()
        .filter(|(owner, _, _)| owner == class)
        .map(|(_, kind, name)| (*kind, name.clone()))
        .collect();
    let mut imported = Vec::new();
    for trait_use in trait_uses.iter() {
        for trait_name in &trait_use.trait_names {
            let trait_key = key(&trait_name.as_canonical());
            flatten_traits(&trait_key, uses, docs, done);
            for ((owner, kind, name), doc) in &docs.members {
                if owner == &trait_key {
                    imported.push(((*kind, name.clone()), doc.clone()));
                }
            }
            for adaptation in &trait_use.adaptations {
                let TraitAdaptation::Alias { method, alias: Some(alias), .. } = adaptation else {
                    continue;
                };
                let source = (trait_key.clone(), DocMemberKind::Method, method.to_ascii_lowercase());
                if let Some(doc) = docs.members.get(&source) {
                    imported.push(((DocMemberKind::Method, alias.to_ascii_lowercase()), doc.clone()));
                }
            }
        }
    }
    for ((kind, name), doc) in imported {
        if !own.contains(&(kind, name.clone())) {
            docs.members.entry((class.to_string(), kind, name)).or_insert(doc);
        }
    }
}
