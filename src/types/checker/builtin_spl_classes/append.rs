//! Purpose:
//! Injects AppendIterator, whose methods follow ext/spl/spl_iterators.c step by step.
//!
//! Called from:
//! - `super::inject_builtin_spl_classes()`.
//!
//! Key details:
//! - The appended iterators live in a plain ArrayIterator, the one `getArrayIterator()` returns;
//!   its position is the iterator being walked. Nothing points back at the AppendIterator, so
//!   dropping it frees both objects at once.
//! - The current element is read ahead and kept: `valid()` and `key()` only look at the copy.
//! - `inner` names the ArrayIterator itself while no iterator is being walked (`walking` false),
//!   because the inherited property is typed and php allocates no object for that state.

use crate::fast_hash::FastMap as HashMap;

use crate::parser::ast::{BinOp, ClassMethod, ClassProperty, Expr, Stmt, TypeExpr};
use crate::types::traits::FlattenedClass;

use super::common::*;
use super::forwarding::{inner_call, inner_expr};

/// Inserts AppendIterator into the supplied builtin metadata registry.
pub(super) fn insert_classes(class_map: &mut HashMap<String, FlattenedClass>) {
    class_map.insert(
        "AppendIterator".to_string(),
        FlattenedClass {
            name: "AppendIterator".to_string(),
            span: crate::span::Span::dummy(),
            extends: Some("IteratorIterator".to_string()),
            implements: Vec::new(),
            is_abstract: false,
            is_final: false,
            is_readonly_class: false,
            properties: append_iterator_properties(),
            methods: spl_append_iterator_methods(),
            attributes: Vec::new(),
            constants: Vec::new(),
            used_traits: Vec::new(),
            trait_aliases: Vec::new(),
        },
    );
}

/// Builds the hidden state of an AppendIterator.
fn append_iterator_properties() -> Vec<ClassProperty> {
    vec![
        storage_property("arrayIterator", named_type("ArrayIterator")),
        storage_property_default("walking", TypeExpr::Bool, bool_expr(false)),
        storage_property_default("fetched", TypeExpr::Bool, bool_expr(false)),
        storage_property_default("currentData", mixed_type(), null_expr()),
        storage_property_default("currentKey", mixed_type(), null_expr()),
    ]
}

/// Builds the method list for SPL append iterator.
fn spl_append_iterator_methods() -> Vec<ClassMethod> {
    vec![
        method_with_body("__construct", Vec::new(), Some(TypeExpr::Void), append_construct_body()),
        method_with_body(
            "append",
            vec![param("iterator", named_type("Iterator"))],
            Some(TypeExpr::Void),
            append_append_body(),
        ),
        method_with_body("rewind", Vec::new(), Some(TypeExpr::Void), append_rewind_body()),
        method_with_body("valid", Vec::new(), Some(TypeExpr::Bool), return_body(own("fetched"))),
        method_with_body("current", Vec::new(), Some(mixed_type()), append_current_body()),
        method_with_body("key", Vec::new(), Some(mixed_type()), return_body(own("currentKey"))),
        method_with_body("next", Vec::new(), Some(TypeExpr::Void), append_next_body()),
        method_with_body(
            "getInnerIterator",
            Vec::new(),
            Some(TypeExpr::Nullable(Box::new(named_type("Iterator")))),
            append_get_inner_iterator_body(),
        ),
        method_with_body(
            "getIteratorIndex",
            Vec::new(),
            Some(mixed_type()),
            return_body(list_call("key", Vec::new())),
        ),
        method_with_body(
            "getArrayIterator",
            Vec::new(),
            Some(named_type("ArrayIterator")),
            return_body(own("arrayIterator")),
        ),
        method_with_body(NEXT_ITERATOR, Vec::new(), Some(TypeExpr::Bool), next_iterator_body()),
        method_with_body(FETCH, Vec::new(), Some(TypeExpr::Void), fetch_body()),
    ]
}

/// Hidden method: `spl_append_it_next_iterator()`.
const NEXT_ITERATOR: &str = "__elephcAppendNextIterator";
/// Hidden method: `spl_append_it_fetch()`.
const FETCH: &str = "__elephcAppendFetch";

/// Reads one of the iterator's own properties.
fn own(property: &str) -> Expr {
    property_access(this_expr(), property)
}

/// Calls a method of the ArrayIterator holding the appended iterators.
fn list_call(method: &str, args: Vec<Expr>) -> Expr {
    method_call(own("arrayIterator"), method, args)
}

/// Calls one of the iterator's own methods without arguments.
fn own_call(method: &str) -> Expr {
    method_call(this_expr(), method, Vec::new())
}

/// Whether the iterator being walked has an element (`spl_dual_it_valid()`).
fn inner_valid_expr() -> Expr {
    binary_expr(own("walking"), BinOp::And, inner_call("valid"))
}

/// Drops the element read ahead (`spl_dual_it_free()`).
fn free_current_stmts() -> Vec<Stmt> {
    vec![
        property_assign_stmt(this_expr(), "fetched", bool_expr(false)),
        property_assign_stmt(this_expr(), "currentData", null_expr()),
        property_assign_stmt(this_expr(), "currentKey", null_expr()),
    ]
}

/// Reads the element of the iterator being walked, its value first (`spl_dual_it_fetch()`).
fn read_current_stmts() -> Vec<Stmt> {
    vec![
        property_assign_stmt(this_expr(), "currentData", inner_call("current")),
        property_assign_stmt(this_expr(), "fetched", bool_expr(true)),
        property_assign_stmt(this_expr(), "currentKey", inner_call("key")),
    ]
}

/// Builds the constructor: an empty list and no iterator to walk.
fn append_construct_body() -> Vec<Stmt> {
    vec![
        property_assign_stmt(this_expr(), "arrayIterator", new_object_expr("ArrayIterator", Vec::new())),
        property_assign_stmt(this_expr(), "inner", own("arrayIterator")),
    ]
}

/// Builds the step to the list's current iterator: rewinds it and answers whether there is one.
fn next_iterator_body() -> Vec<Stmt> {
    let mut body = free_current_stmts();
    body.extend([
        property_assign_stmt(this_expr(), "walking", bool_expr(false)),
        property_assign_stmt(this_expr(), "inner", own("arrayIterator")),
        if_stmt(not_expr(list_call("valid", Vec::new())), return_body(bool_expr(false)), None),
        property_assign_stmt(this_expr(), "inner", list_call("current", Vec::new())),
        property_assign_stmt(this_expr(), "walking", bool_expr(true)),
        expr_stmt(inner_call("rewind")),
        return_stmt(bool_expr(true)),
    ]);
    body
}

/// Builds the read of the next element, skipping the iterators that have none left.
fn fetch_body() -> Vec<Stmt> {
    let mut body = vec![while_stmt(
        not_expr(inner_valid_expr()),
        vec![
            expr_stmt(list_call("next", Vec::new())),
            if_stmt(not_expr(own_call(NEXT_ITERATOR)), vec![return_void_stmt()], None),
        ],
    )];
    body.extend(read_current_stmts());
    body
}

/// Builds `append()`: the new iterator becomes the walked one when no other has an element left.
fn append_append_body() -> Vec<Stmt> {
    vec![
        assign_stmt(
            "exhausted",
            binary_expr(list_call("valid", Vec::new()), BinOp::And, not_expr(inner_valid_expr())),
        ),
        expr_stmt(list_call("append", vec![var_expr("iterator")])),
        if_stmt(var_expr("exhausted"), vec![expr_stmt(list_call("next", Vec::new()))], None),
        if_stmt(
            not_expr(inner_valid_expr()),
            vec![
                if_stmt(
                    not_expr(list_call("valid", Vec::new())),
                    vec![expr_stmt(list_call("rewind", Vec::new()))],
                    None,
                ),
                expr_stmt(own_call(NEXT_ITERATOR)),
                expr_stmt(own_call(FETCH)),
            ],
            None,
        ),
    ]
}

/// Builds `rewind()`: back to the first iterator, which is rewound too.
fn append_rewind_body() -> Vec<Stmt> {
    vec![
        expr_stmt(list_call("rewind", Vec::new())),
        if_stmt(own_call(NEXT_ITERATOR), vec![expr_stmt(own_call(FETCH))], None),
    ]
}

/// Builds `current()`, which reads the element again.
fn append_current_body() -> Vec<Stmt> {
    let mut body = free_current_stmts();
    body.push(if_stmt(inner_valid_expr(), read_current_stmts(), None));
    body.push(return_stmt(own("currentData")));
    body
}

/// Builds `next()`.
fn append_next_body() -> Vec<Stmt> {
    let mut forward = free_current_stmts();
    forward.push(expr_stmt(inner_call("next")));
    vec![if_stmt(inner_valid_expr(), forward, None), expr_stmt(own_call(FETCH))]
}

/// Builds `getInnerIterator()`: null while no iterator is walked.
fn append_get_inner_iterator_body() -> Vec<Stmt> {
    vec![if_stmt(not_expr(own("walking")), null_return_body(), None), return_stmt(inner_expr())]
}
