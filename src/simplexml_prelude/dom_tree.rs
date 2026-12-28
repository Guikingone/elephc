//! Purpose:
//! The SimpleXML-side bridge of DOM package P4: the externs of the `elephc_xml` bridge and the
//! `SimpleXMLElement` methods the DOM prelude calls to relink, remove and describe nodes of the
//! shared libxml2 tree, and to validate a document.
//!
//! Called from:
//! - `crate::simplexml_prelude::declarations()` (through `extend`).
//!
//! Key details:
//! - The DOM prelude reaches the bridge only through these methods, called on the bound
//!   `SimpleXMLElement` object. A program that never binds a node to the native tree (a
//!   free-standing DOM built with `createElement`) therefore never references the externs and
//!   does not link libxml2.
//! - `elephc_xml_sx_dom_tree` / `elephc_xml_sx_dom_ns` live in
//!   `crates/elephc-xml/src/simplexml/dom_tree.rs`.

use crate::parser::ast::{BinOp, CType, CastType, Program, Stmt, StmtKind, TypeExpr};
use crate::synthetic_class::*;

fn extern_dom_tree() -> Stmt {
    extern_fn("elephc_xml_sx_dom_tree", "elephc_xml")
        .param("handle", CType::Int)
        .param("operation", CType::Int)
        .param("node", CType::Int)
        .param("reference", CType::Int)
        .param("document_parent", CType::Int)
        .returns(CType::Int)
        .build()
}

fn extern_dom_ns() -> Stmt {
    extern_fn("elephc_xml_sx_dom_ns", "elephc_xml")
        .param("handle", CType::Int)
        .param("operation", CType::Int)
        .param("key", CType::Str)
        .returns(CType::Str)
        .build()
}

/// The bridge's validator; see `crates/elephc-xml/src/simplexml/dom_validate.rs`.
fn extern_dom_validate() -> Stmt {
    extern_fn("elephc_xml_sx_dom_validate", "elephc_xml")
        .param("handle", CType::Int)
        .param("xml", CType::Str)
        .param("xml_length", CType::Int)
        .param("kind", CType::Int)
        .param("source", CType::Str)
        .param("length", CType::Int)
        .param("options", CType::Int)
        .returns(CType::Int)
        .build()
}

/// `__elephc_simplexml_validate_dom`: validates a document, reports what libxml2 found as `caller`
/// and answers whether it is valid. A document without a native tree is validated from its XML.
fn validate_dom() -> Stmt {
    let unusable = |kind: i64, name: &str| {
        s_if(
            e_binop(e_binop(e_var("result"), BinOp::Lt, e_int(0)), BinOp::And, e_binop(e_var("kind"), BinOp::StrictEq, e_int(kind))),
            vec![s_expr(e_call("__elephc_simplexml_warn", vec![e_binop(
                e_binop(e_str("Warning: "), BinOp::Concat, e_var("caller")),
                BinOp::Concat,
                e_str(&format!(": Invalid {name}\n")),
            )]))],
            vec![],
            None,
        )
    };
    function("__elephc_simplexml_validate_dom")
        .param("document", t_class("DOMDocument"))
        .param("kind", TypeExpr::Int)
        .param("source", TypeExpr::Str)
        .param("length", TypeExpr::Int)
        .param("options", TypeExpr::Int)
        .param("caller", TypeExpr::Str)
        .returns(TypeExpr::Bool)
        .body(vec![
            s_assign("bound", e_prop(e_var("document"), "__elephc_simplexml")),
            s_if(
                e_instance_of(e_var("bound"), "SimpleXMLElement"),
                vec![s_assign("result", e_method_call(e_var("bound"), "__elephc_dom_validate", vec![
                    e_var("kind"), e_var("source"), e_var("length"), e_var("options"),
                ]))],
                vec![],
                Some(vec![
                    s_assign("xml", e_cast(CastType::String, e_method_call(e_var("document"), "saveXML", vec![]))),
                    s_assign("result", e_call("elephc_xml_sx_dom_validate", vec![
                        e_int(0), e_var("xml"), e_call("strlen", vec![e_var("xml")]),
                        e_var("kind"), e_var("source"), e_var("length"), e_var("options"),
                    ])),
                ]),
            ),
            s_expr(e_call("__elephc_simplexml_report_diagnostics", vec![e_var("caller")])),
            unusable(1, "Schema"),
            unusable(2, "RelaxNG"),
            s_return(e_binop(e_var("result"), BinOp::StrictEq, e_int(1))),
        ])
        .build()
}

fn members() -> Stmt {
    class("SimpleXMLElement")
        .method(
            method("__elephc_dom_tree_op")
                .param("operation", TypeExpr::Int)
                .param("node", TypeExpr::Int)
                .param("reference", TypeExpr::Int)
                .param("documentParent", TypeExpr::Int)
                .returns(TypeExpr::Int)
                .body(vec![s_return(e_call(
                    "elephc_xml_sx_dom_tree",
                    vec![
                        e_this_prop("__elephc_handle"),
                        e_var("operation"),
                        e_var("node"),
                        e_var("reference"),
                        e_var("documentParent"),
                    ],
                ))]),
        )
        .method(
            method("__elephc_dom_ns_op")
                .param("operation", TypeExpr::Int)
                .param("key", TypeExpr::Str)
                .returns(TypeExpr::Str)
                .body(vec![s_return(e_call(
                    "elephc_xml_sx_dom_ns",
                    vec![e_this_prop("__elephc_handle"), e_var("operation"), e_var("key")],
                ))]),
        )
        .method(
            method("__elephc_dom_validate")
                .param("kind", TypeExpr::Int)
                .param("source", TypeExpr::Str)
                .param("length", TypeExpr::Int)
                .param("options", TypeExpr::Int)
                .returns(TypeExpr::Int)
                .body(vec![s_return(e_call(
                    "elephc_xml_sx_dom_validate",
                    vec![
                        e_this_prop("__elephc_handle"),
                        e_str(""),
                        e_int(0),
                        e_var("kind"),
                        e_var("source"),
                        e_var("length"),
                        e_var("options"),
                    ],
                ))]),
        )
        .build()
}

/// Adds the externs, the validation helper and the methods to the built SimpleXML prelude.
pub(super) fn extend(program: &mut Program) {
    let extra = members();
    let StmtKind::ClassDecl { methods: extra_methods, .. } = &extra.kind else { unreachable!() };
    for declaration in program.iter_mut() {
        if let StmtKind::ClassDecl { name, methods, .. } = &mut declaration.kind {
            if name == "SimpleXMLElement" {
                methods.extend(extra_methods.iter().cloned());
            }
        }
    }
    for mut declaration in [extern_dom_tree(), extern_dom_ns(), extern_dom_validate(), validate_dom()] {
        declaration.span = crate::span::Span::synthetic();
        program.push(declaration);
    }
}
