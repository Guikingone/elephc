//! Purpose:
//! Lists PHP-visible classes php-src declares `internal` and `final`, which is the pair
//! `ReflectionClass::newInstanceWithoutConstructor()` refuses to instantiate, plus the
//! prelude classes php-src additionally declares `readonly`.
//!
//! Called from:
//! - `elephc::ir_lower::expr::reflection_class_calls` and the generated compatibility docs.
//!
//! Key details:
//! - elephc declares these classes from a prelude with source-like spans so their PHP-visible
//!   methods (including `__debugInfo()`) run through the ordinary user-class pipeline. That
//!   makes `ClassInfo::is_internal` false, so the reflection refusal has to key off this list
//!   instead of the class-table flag.
//! - Names are canonical PHP spellings without a leading separator.

/// The final internal classes php refuses to create without their constructor: every one whose
/// objects php builds through a `create_object` handler. A final class without one, such as
/// `Attribute`, is allowed and stays out. Taken from php 8.5 with every bundled extension loaded.
pub const INTERNAL_FINAL_CLASSES: &[&str] = &[
    "__PHP_Incomplete_Class", "AddressInfo", "BcMath\\Number", "Closure", "CurlHandle",
    "CurlMultiHandle", "CurlShareHandle", "CurlSharePersistentHandle", "Dba\\Connection",
    "DeflateContext", "Dom\\HTMLDocument", "Dom\\TokenList", "Dom\\XMLDocument", "Dom\\XPath",
    "DOMException", "FFI", "FFI\\CData", "FFI\\CType", "FFI\\ParserException", "Fiber",
    "FiberError", "FTP\\Connection", "GdFont", "GdImage", "Generator", "GMP", "HashContext",
    "InflateContext", "InternalIterator", "IntlListFormatter", "LDAP\\Connection", "LDAP\\Result",
    "LDAP\\ResultEntry", "mysqli_driver", "mysqli_sql_exception", "mysqli_warning",
    "OpenSSLAsymmetricKey", "OpenSSLCertificate", "OpenSSLCertificateSigningRequest", "PDORow",
    "PgSql\\Connection", "PgSql\\Lob", "PgSql\\Result", "Random\\Engine\\Mt19937",
    "Random\\Engine\\PcgOneseq128XslRr64", "Random\\Engine\\Secure",
    "Random\\Engine\\Xoshiro256StarStar", "Random\\Randomizer", "ReflectionFiber",
    "ReflectionGenerator", "ReflectionReference", "Shmop", "Soap\\Sdl", "Soap\\Url", "Socket",
    "SysvMessageQueue", "SysvSemaphore", "SysvSharedMemory", "tidyNode", "Uri\\Rfc3986\\Uri",
    "Uri\\WhatWg\\Url", "WeakMap", "WeakReference", "XMLParser",
];

/// Classes php-src declares both `internal` and `readonly` while elephc declares them in a
/// prelude. `readonly` carries the engine's no-dynamic-properties flag, so an undeclared write
/// compiles but raises `Cannot create dynamic property C::$p` at runtime.
pub const INTERNAL_READONLY_CLASSES: &[&str] = &["Uri\\Rfc3986\\Uri", "Uri\\WhatWg\\Url"];

/// Returns whether `class_name` is one of the prelude classes php-src declares internal readonly.
pub fn is_internal_readonly_class(class_name: &str) -> bool {
    INTERNAL_READONLY_CLASSES
        .iter()
        .any(|name| class_name.trim_start_matches('\\').eq_ignore_ascii_case(name))
}

/// Returns whether PHP forbids dynamic properties on this prelude-backed internal class.
pub fn internal_class_forbids_dynamic_properties(class_name: &str) -> bool {
    is_internal_readonly_class(class_name)
        || crate::lookup_class(class_name).is_some_and(|class| class.no_dynamic_properties)
}
