//! Purpose:
//! The synthetic `date_parse_from_format` method; parsing happens in the elephc-tz bridge.
//!
//! Called from:
//! - DateTime procedural helper method assembly.
//!
//! Key details:
//! - Heterogeneous component results retain explicit false values for absent fields.

use super::*;

/// Builds the internal static `__elephc_date_parse_from_format(string $format, string $datetime)`
/// method on `DateTime` that backs the `date_parse_from_format()` procedural function (the
/// name resolver desugars the call to this static method). Returns PHP's component array (`mixed`,
/// since values are heterogeneous int|false). Self-contained AST-built body, like
/// `createFromFormat`.
pub(super) fn datetime_date_parse_from_format() -> ClassMethod {
    let body = super::resolve::date_parse_from_format();
    ClassMethod {
        type_params: Vec::new(),
        name: "__elephc_date_parse_from_format".to_string(),
        visibility: Visibility::Public,
        is_static: true,
        is_abstract: false,
        is_final: false,
        has_body: true,
        params: vec![
            ("format".to_string(), Some(TypeExpr::Str), None, false),
            ("datetime".to_string(), Some(TypeExpr::Str), None, false),
        ],
        param_attributes: Vec::new(),
        variadic: None,
        variadic_by_ref: false,
        variadic_type: None,
        return_type: Some(TypeExpr::Named(Name::unqualified("mixed"))),
        by_ref_return: false,
        body,
        span: dummy(),
        attributes: Vec::new(),
    }
}
