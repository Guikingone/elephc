//! Purpose:
//! `DOMDocument::validate()`, `schemaValidate*()` and `relaxNGValidate*()`: validation of a
//! document against its DTD, an XML Schema or a RELAX NG grammar.
//!
//! Called from:
//! - The DOM prelude's `__elephc_dom_validate` helper.
//!
//! Key details:
//! - The document is the one a wrapper shares, or the XML text of a document whose nodes were
//!   all built by the program and which therefore has no native tree.
//! - Errors wait in `diagnostics` like those of every other operation.

use super::*;

extern "C" {
    #[link_name = "elephc_libxml2_v1_sx_validate"]
    fn validate(doc: Node, xml: *const c_char, xml_length: i32, kind: i32, source: *const c_char,
        length: i32, options: i32, diagnostics: *mut *mut c_char) -> i32;
}

/// Validates the document of `handle`, or `xml` when `handle` is 0. `kind` is 0 for the DTD, 1 for
/// an XML Schema and 2 for RELAX NG; `source` is a grammar of `length` bytes, or the path of one
/// when `length` is negative. Returns 1 when valid, 0 when not, -1 when the grammar is unusable.
#[no_mangle]
pub unsafe extern "C" fn elephc_xml_sx_dom_validate(handle: i64, xml: *const c_char, xml_length: i64,
    kind: i64, source: *const c_char, length: i64, options: i64) -> i64 {
    super::abi::guard(|| {
        diagnostics::reset();
        crate::ffi::init_library();
        let view = super::abi::view(handle);
        if handle != 0 && view.is_none() { return -1; }
        let (Ok(xml_length), Ok(length)) = (i32::try_from(xml_length), i32::try_from(length)) else { return -1; };
        if xml.is_null() || source.is_null() { return -1; }
        let raw = view.as_ref().map_or(std::ptr::null_mut(), |view| view.doc.raw);
        let mut messages: diagnostics::Buffers = [std::ptr::null_mut(); 2];
        let result = validate(raw, xml, xml_length, kind as i32, source, length, options as i32, messages.as_mut_ptr());
        diagnostics::capture(messages);
        i64::from(result)
    })
}
