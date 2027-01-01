//! Purpose:
//! `DOMDocument::validate()`, `schemaValidate()`, `schemaValidateSource()`, `relaxNGValidate()`
//! and `relaxNGValidateSource()`.
//!
//! Called from:
//! - `super::extend::PACKAGES`, through `contribute`.
//!
//! Key details:
//! - libxml2 does the work through `__elephc_simplexml_validate_dom` (`simplexml_prelude`). The
//!   helper is called by name, like the loader's, so its prelude is injected with the DOM.
//! - Kinds and the negative length that marks a file name are those of
//!   `crates/elephc-xml/src/simplexml/dom_validate.rs`.

use super::extend::{Contributions, Part};
use crate::parser::ast::{BinOp, Expr, Stmt, TypeExpr};
use crate::synthetic_class::*;

/// Validation against the DTD, an XML Schema and a RELAX NG grammar.
const DTD: i64 = 0;
const SCHEMA: i64 = 1;
const RELAX_NG: i64 = 2;

/// `return` of the shared helper's answer for one validation.
fn s_validate(caller: &str, kind: i64, source: Expr, length: Expr, options: Expr) -> Stmt {
    s_return(e_expr_call(
        e_str("__elephc_simplexml_validate_dom"),
        vec![e_this(), e_int(kind), source, length, options, e_str(&format!("DOMDocument::{caller}()"))],
    ))
}

/// Refuses an empty grammar argument with php's `ValueError`.
fn s_refuse_empty(caller: &str, parameter: &str) -> Stmt {
    s_if(
        e_binop(e_var(parameter), BinOp::StrictEq, e_str("")),
        vec![s_throw(e_new_fq("ValueError", vec![e_str(&format!(
            "DOMDocument::{caller}(): Argument #1 (${parameter}) must not be empty"
        ))]))],
        vec![],
        None,
    )
}

/// A method reading its grammar from a file, whose name php makes absolute for its errors.
fn from_file(name: &str, kind: i64, options: Expr) -> Vec<Stmt> {
    let nul = format!("DOMDocument::{name}(): Argument #1 ($filename) must not contain any null bytes");
    vec![
        s_refuse_empty(name, "filename"),
        s_reject_nul_byte("filename", "ValueError", &nul),
        s_validate(name, kind, e_expr_call(e_str("__elephc_libxml_expand_path"), vec![e_var("filename")]), e_neg(e_int(1)), options),
    ]
}

/// A method given its grammar as a string.
fn from_string(name: &str, kind: i64, options: Expr) -> Vec<Stmt> {
    vec![
        s_refuse_empty(name, "source"),
        s_validate(name, kind, e_var("source"), e_call("strlen", vec![e_var("source")]), options),
    ]
}

/// Registers the five validation methods on `DOMDocument`.
pub(super) fn contribute(contributions: &mut Contributions) {
    contributions.members(
        Part::Walker,
        class("DOMDocument")
            .method(
                method("validate")
                    .returns(TypeExpr::Bool)
                    .body(vec![s_validate("validate", DTD, e_str(""), e_int(0), e_int(0))]),
            )
            .method(
                method("schemaValidate")
                    .param("filename", TypeExpr::Str)
                    .param_default("flags", TypeExpr::Int, e_int(0))
                    .returns(TypeExpr::Bool)
                    .body(from_file("schemaValidate", SCHEMA, e_var("flags"))),
            )
            .method(
                method("schemaValidateSource")
                    .param("source", TypeExpr::Str)
                    .param_default("flags", TypeExpr::Int, e_int(0))
                    .returns(TypeExpr::Bool)
                    .body(from_string("schemaValidateSource", SCHEMA, e_var("flags"))),
            )
            .method(
                method("relaxNGValidate")
                    .param("filename", TypeExpr::Str)
                    .returns(TypeExpr::Bool)
                    .body(from_file("relaxNGValidate", RELAX_NG, e_int(0))),
            )
            .method(
                method("relaxNGValidateSource")
                    .param("source", TypeExpr::Str)
                    .returns(TypeExpr::Bool)
                    .body(from_string("relaxNGValidateSource", RELAX_NG, e_int(0))),
            ),
    );
}
