//! Purpose:
//! AST-built `DateTimeZone` serialization surface: `__serialize()`, `__unserialize()`,
//! `__set_state()`, `__debugInfo()` and the property table `json_encode()` writes.
//!
//! Called from:
//! - `DateTimeZone` declaration injection.
//!
//! Key details:
//! - php stores a zone in C and shows it as `timezone_type` (1 offset, 2 abbreviation,
//!   3 identifier) and `timezone`. elephc's backing properties are compiler storage, so every
//!   projection starts from the object-to-array cast and drops them, keeping the properties a
//!   subclass declares or creates. php writes those after the two fields in `serialize()` and
//!   before them in `json_encode()` and `var_dump()`.

use super::*;
use crate::parser::ast::CastType;
use crate::synthetic_class::{
    e_array, e_binop, e_call, e_cast, e_int, e_method_call, e_new, e_null, e_null_coalesce,
    e_index, e_not, e_str, e_this, e_this_prop, e_var, s_array_assign, s_assign, s_continue,
    s_foreach, s_if, s_return, s_throw, t_mixed,
};

/// elephc's backing properties of a zone.
const BACKING: [&str; 3] = ["name", "__elephc_fixed", "__elephc_fixed_offset"];

/// `$result[$k] = $v` for every property of `$this` that is neither backing storage nor a
/// NUL-mangled slot.
fn copy_user_properties() -> Stmt {
    let mut skipped = e_binop(
        e_call("strpos", vec![e_cast(CastType::String, e_var("k")), e_str("\0")]),
        BinOp::StrictEq,
        e_int(0),
    );
    for name in BACKING {
        skipped = e_binop(skipped, BinOp::Or, e_binop(e_var("k"), BinOp::StrictEq, e_str(name)));
    }
    s_foreach(
        e_cast(CastType::Array, e_this()),
        Some("k"),
        "v",
        vec![
            s_if(skipped, vec![s_continue(1)], Vec::new(), None),
            s_array_assign("result", e_var("k"), e_var("v")),
        ],
    )
}

/// The `timezone_type` expression over the zone's backing properties.
fn zone_type() -> Expr {
    let first = || e_call("substr", vec![e_this_prop("name"), e_int(0), e_int(1)]);
    let signed = e_binop(
        e_binop(first(), BinOp::StrictEq, e_str("+")),
        BinOp::Or,
        e_binop(first(), BinOp::StrictEq, e_str("-")),
    );
    crate::synthetic_class::e_ternary(
        signed,
        e_int(1),
        crate::synthetic_class::e_ternary(e_this_prop("__elephc_fixed"), e_int(2), e_int(3)),
    )
}

/// The two php fields, as statements appending to `$result`.
fn append_zone_fields() -> [Stmt; 2] {
    [
        s_array_assign("result", e_str("timezone_type"), zone_type()),
        s_array_assign("result", e_str("timezone"), e_this_prop("name")),
    ]
}

/// `__elephc_json()`: the property table `json_encode()` writes and `__debugInfo()` shows.
pub(super) fn datetime_zone_json_projection() -> ClassMethod {
    let mut body = vec![s_assign("result", e_array(vec![])), copy_user_properties()];
    body.extend(append_zone_fields());
    body.push(s_return(e_var("result")));
    method("__elephc_json", Vec::new(), Some(t_mixed()), body)
}

/// `__serialize(): array`.
pub(super) fn datetime_zone_serialize() -> ClassMethod {
    let mut body = vec![s_assign("result", e_array(vec![]))];
    body.extend(append_zone_fields());
    body.push(copy_user_properties());
    body.push(s_return(e_var("result")));
    method(
        "__serialize",
        Vec::new(),
        Some(TypeExpr::Array(Box::new(t_mixed()))),
        body,
    )
}

/// `__unserialize(array $data): void`, throwing php's error for a payload it rejects.
pub(super) fn datetime_zone_unserialize() -> ClassMethod {
    let invalid = || {
        s_throw(e_new(
            "Error",
            vec![e_str("Invalid serialization data for DateTimeZone object")],
        ))
    };
    let field = |name: &str| e_null_coalesce(e_index(e_var("data"), e_str(name)), e_null());
    let mut body = vec![
        s_assign("type", field("timezone_type")),
        s_assign("zone", field("timezone")),
        s_if(
            e_binop(
                e_not(e_call("is_int", vec![e_var("type")])),
                BinOp::Or,
                e_not(e_call("is_string", vec![e_var("zone")])),
            ),
            vec![invalid()],
            Vec::new(),
            None,
        ),
        crate::synthetic_class::s_try(
            vec![s_assign("parsed", e_new("DateTimeZone", vec![e_var("zone")]))],
            vec![(vec!["Throwable"], Some("error"), vec![invalid()])],
            None,
        ),
    ];
    for property in BACKING {
        body.push(assign_this_property(
            property,
            crate::synthetic_class::e_prop(e_var("parsed"), property),
        ));
    }
    body.extend(restore_leftover_unserialize_properties(&["timezone_type", "timezone"]));
    method(
        "__unserialize",
        vec![("data".to_string(), Some(TypeExpr::Named(Name::unqualified("array"))), None, false)],
        Some(TypeExpr::Void),
        body,
    )
}

/// `__debugInfo(): array`, what `var_dump()`, `print_r()` and `var_export()` show.
pub(super) fn datetime_zone_debug_info() -> ClassMethod {
    method(
        "__debugInfo",
        Vec::new(),
        Some(t_mixed()),
        vec![s_return(e_method_call(e_this(), "__elephc_json", vec![]))],
    )
}

/// `static __set_state(array $array)`: php builds the base class even for a subclass.
pub(super) fn set_state(class_name: &str) -> ClassMethod {
    let mut built = method(
        "__set_state",
        vec![("array".to_string(), Some(TypeExpr::Named(Name::unqualified("array"))), None, false)],
        Some(TypeExpr::Named(Name::unqualified(class_name))),
        vec![
            s_assign("object", e_new(class_name, Vec::new())),
            crate::synthetic_class::s_expr(e_method_call(
                e_var("object"),
                "__unserialize",
                vec![e_var("array")],
            )),
            s_return(e_var("object")),
        ],
    );
    built.is_static = true;
    built
}
