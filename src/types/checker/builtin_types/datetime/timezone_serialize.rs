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
    e_index, e_instance_of, e_not, e_str, e_this, e_this_prop, e_var, s_array_assign, s_assign, s_continue,
    s_foreach, s_if, s_return, s_throw, t_array, t_mixed,
};

/// elephc's backing properties of a zone.
const BACKING: [&str; 3] = ["__elephc_name", "__elephc_fixed", "__elephc_fixed_offset"];

/// `$result[$k] = $v` for every property of `source` but elephc's backing storage. A subclass's
/// protected and private properties keep their NUL-mangled keys, which php serializes and dumps
/// but leaves out of `json_encode()` (`public_only`).
fn copy_user_properties(source: Expr, public_only: bool) -> Stmt {
    let mut skipped = e_binop(e_var("k"), BinOp::StrictEq, e_str(BACKING[0]));
    if public_only {
        let mangled = e_call("strpos", vec![e_cast(CastType::String, e_var("k")), e_str("\0")]);
        skipped = e_binop(skipped, BinOp::Or, e_binop(mangled, BinOp::StrictEq, e_int(0)));
    }
    for name in &BACKING[1..] {
        skipped = e_binop(skipped, BinOp::Or, e_binop(e_var("k"), BinOp::StrictEq, e_str(name)));
    }
    s_foreach(
        e_cast(CastType::Array, source),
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
    let first = || e_call("substr", vec![e_this_prop("__elephc_name"), e_int(0), e_int(1)]);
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
        s_array_assign("result", e_str("timezone"), e_this_prop("__elephc_name")),
    ]
}

/// `__elephc_json()`: the property table `json_encode()` writes and `__debugInfo()` shows.
pub(super) fn datetime_zone_json_projection() -> ClassMethod {
    let mut body = vec![s_assign("result", e_array(vec![])), copy_user_properties(e_this(), true)];
    body.push(s_return(e_var("result")));
    method("__elephc_json", Vec::new(), Some(t_mixed()), body)
}

/// `__elephc_cast($raw)`: the array an `(array)` cast of a zone yields, from its stored
/// properties. The runtime cast calls it through `_class_cast_projection_ptrs`. A zone whose
/// constructor never ran has no name and shows no field.
pub(super) fn datetime_zone_cast_projection() -> ClassMethod {
    let mut body = vec![
        s_assign("result", e_array(vec![])),
        copy_user_properties(e_var("raw"), false),
        s_if(
            e_binop(e_this_prop("__elephc_name"), BinOp::StrictEq, e_str("")),
            vec![s_return(e_var("result"))],
            Vec::new(),
            None,
        ),
    ];
    body.extend(append_zone_fields());
    body.push(s_return(e_var("result")));
    method("__elephc_cast", vec![("raw".to_string(), Some(t_mixed()), None, false)], Some(t_mixed()), body)
}

/// `__serialize(): array`.
pub(super) fn datetime_zone_serialize() -> ClassMethod {
    // One keyed literal, as `DateTime::__serialize()` builds it: appending the fields to an empty
    // array converts it on the second, differently typed value, and a direct call of this method
    // then keeps the whole result alive.
    let fields = Expr::new(
        ExprKind::ArrayLiteralAssoc(vec![
            (e_str("timezone_type"), zone_type()),
            (e_str("timezone"), e_this_prop("__elephc_name")),
        ]),
        dummy(),
    );
    let mut body = vec![s_assign("result", fields), copy_user_properties(e_this(), false)];
    body.push(s_return(e_var("result")));
    method(
        "__serialize",
        Vec::new(),
        // php's `array` hint: an indexed `array<mixed>` hint would convert the keyed result and
        // lose the hash it came from.
        Some(t_array()),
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
    let mut body = vec![s_assign("result", e_array(vec![])), copy_user_properties(e_this(), false)];
    body.extend(append_zone_fields());
    body.push(s_return(e_var("result")));
    method("__debugInfo", Vec::new(), Some(t_mixed()), body)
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

/// `static __elephc_compare(mixed $left, mixed $right): int`, php's `timezone_compare`: two zones
/// of different kinds cannot be compared, two of one kind are equal when their names are. 3 leaves
/// a pair holding anything else to the runtime's own rule.
pub(super) fn datetime_zone_compare() -> ClassMethod {
    let zone = |side: &str| e_instance_of(e_var(side), "DateTimeZone");
    let fields = |side: &str| e_method_call(e_var(side), "__elephc_json", vec![]);
    let field = |side: &str, name: &str| e_index(e_var(side), e_str(name));
    let mut built = method(
        "__elephc_compare",
        vec![
            ("left".to_string(), Some(t_mixed()), None, false),
            ("right".to_string(), Some(t_mixed()), None, false),
        ],
        Some(TypeExpr::Int),
        vec![
            s_if(
                e_not(e_binop(zone("left"), BinOp::And, zone("right"))),
                vec![s_return(e_int(3))],
                Vec::new(),
                None,
            ),
            s_assign("a", fields("left")),
            s_assign("b", fields("right")),
            s_if(
                e_binop(field("a", "timezone_type"), BinOp::StrictNotEq, field("b", "timezone_type")),
                vec![s_throw(e_new(
                    "DateException",
                    vec![e_str("Cannot compare two different kinds of DateTimeZone objects")],
                ))],
                Vec::new(),
                None,
            ),
            s_return(crate::synthetic_class::e_ternary(
                e_binop(field("a", "timezone"), BinOp::StrictEq, field("b", "timezone")),
                e_int(0),
                e_int(1),
            )),
        ],
    );
    built.is_static = true;
    built
}
