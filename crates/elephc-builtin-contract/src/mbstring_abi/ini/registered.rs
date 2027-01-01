//! Purpose:
//! Declares the INI directives php registers that no elephc subsystem parses itself: their module,
//! default, access mask and the php versions that have them.
//!
//! Called from:
//! - The shared INI engine behind `ini_get()`, `ini_set()`, `ini_restore()`, `ini_get_all()` and
//!   `phpinfo()`, and the compiler's startup selection of `--ini` overrides.
//!
//! Key details:
//! - Measured on `php -n` 8.5.10 with `ini_get_all()` and `ReflectionExtension::getINIEntries()`.
//! - A directive exists only when its module is part of the binary: [`visible`] decides.
//! - `extension_dir` is empty: a binary loads no shared extension.
//! - Rows are sorted by name; the lookup relies on it.

use super::catalog::Directive;

/// Startup argument naming the extensions of the binary, comma separated. The NUL keeps it apart
/// from every directive name.
pub const MODULES_ARGUMENT: &str = "\0modules";
/// Startup argument holding the php version id the program is compiled for.
pub const VERSION_ARGUMENT: &str = "\0version";
/// Startup argument present in a web build.
pub const WEB_ARGUMENT: &str = "\0web";

/// One directive with the module that registers it and the version range that has it.
pub struct Registered {
    pub directive: Directive,
    pub module: &'static str,
    pub since: u32,
    pub until: u32,
}

impl Registered {
    /// Restricts the directive to php `version` and later.
    const fn since(mut self, version: u32) -> Self { self.since = version; self }

    /// Restricts the directive to the versions before php `version`.
    const fn until(mut self, version: u32) -> Self { self.until = version; self }
}

/// Builds a row every supported php version has.
const fn entry(name: &'static str, module: &'static str, default: Option<&'static str>, access: u8) -> Registered {
    Registered { directive: Directive { name, default, access }, module, since: 0, until: u32::MAX }
}

/// Modules every binary carries, whatever bridges it links.
const BUILT_IN: [&str; 4] = ["Core", "standard", "date", "session"];

/// Returns whether a binary of php `version` holding the comma-separated `modules` has `row`.
pub fn visible(row: &Registered, version: u32, modules: &str) -> bool {
    version >= row.since && version < row.until
        && (BUILT_IN.contains(&row.module) || modules.split(',').any(|name| name.eq_ignore_ascii_case(row.module)))
}

/// Resolves an exact directive name to its row.
pub fn lookup(name: &[u8]) -> Option<usize> {
    DIRECTIVES.binary_search_by(|row| row.directive.name.as_bytes().cmp(name)).ok()
}

/// The module that registers a directive of the parsed Core catalog (`super::core`).
pub fn core_module(name: &str) -> &'static str {
    match name.split('.').next() {
        Some("date") => "date",
        Some("filter") => "filter",
        Some("pcre") => "pcre",
        _ if name == "default_socket_timeout" => "standard",
        _ => "Core",
    }
}

/// The directives, sorted by name.
pub const DIRECTIVES: [Registered; 169] = [
    entry("SMTP", "Core", Some("localhost"), 7),
    entry("allow_url_fopen", "Core", Some("1"), 4),
    entry("allow_url_include", "Core", Some("0"), 4),
    entry("arg_separator.output", "Core", Some("&"), 7),
    entry("auto_append_file", "Core", None, 6),
    entry("auto_detect_line_endings", "standard", Some("0"), 7),
    entry("auto_globals_jit", "Core", Some("1"), 6),
    entry("auto_prepend_file", "Core", None, 6),
    entry("bcmath.scale", "bcmath", Some("0"), 7),
    entry("browscap", "Core", None, 4),
    entry("cli.pager", "readline", Some(""), 7),
    entry("cli.prompt", "readline", Some("\\b \\> "), 7),
    entry("curl.cainfo", "curl", Some(""), 4),
    entry("date.default_latitude", "date", Some("31.7667"), 7),
    entry("date.default_longitude", "date", Some("35.2333"), 7),
    entry("date.sunrise_zenith", "date", Some("90.833333"), 7),
    entry("date.sunset_zenith", "date", Some("90.833333"), 7),
    entry("default_charset", "Core", Some("UTF-8"), 7),
    entry("default_mimetype", "Core", Some("text/html"), 7),
    entry("disable_classes", "Core", Some(""), 4).until(80500),
    entry("disable_functions", "Core", Some(""), 4),
    entry("display_startup_errors", "Core", Some("1"), 7),
    entry("doc_root", "Core", None, 4),
    entry("docref_ext", "Core", Some(""), 7),
    entry("docref_root", "Core", Some(""), 7),
    entry("enable_dl", "Core", Some("1"), 4),
    entry("enable_post_data_reading", "Core", Some("1"), 6),
    entry("error_append_string", "Core", None, 7),
    entry("error_log", "Core", None, 7),
    entry("error_log_mode", "Core", Some("0644"), 7).since(80200),
    entry("error_prepend_string", "Core", None, 7),
    entry("exif.decode_jis_intel", "exif", Some("JIS"), 7),
    entry("exif.decode_jis_motorola", "exif", Some("JIS"), 7),
    entry("exif.decode_unicode_intel", "exif", Some("UCS-2LE"), 7),
    entry("exif.decode_unicode_motorola", "exif", Some("UCS-2BE"), 7),
    entry("exif.encode_jis", "exif", Some(""), 7),
    entry("exif.encode_unicode", "exif", Some("ISO-8859-15"), 7),
    entry("expose_php", "Core", Some("1"), 4),
    entry("extension_dir", "Core", Some(""), 4),
    entry("fatal_error_backtraces", "Core", Some("1"), 7).since(80500),
    entry("ffi.enable", "FFI", Some("preload"), 4),
    entry("ffi.preload", "FFI", None, 4),
    entry("fiber.stack_size", "Core", None, 7),
    entry("file_uploads", "Core", Some("1"), 4),
    entry("from", "standard", None, 7),
    entry("gd.jpeg_ignore_warning", "gd", Some("1"), 7),
    entry("hard_timeout", "Core", Some("2"), 4),
    entry("highlight.comment", "Core", Some("#FF8000"), 7),
    entry("highlight.default", "Core", Some("#0000BB"), 7),
    entry("highlight.html", "Core", Some("#000000"), 7),
    entry("highlight.keyword", "Core", Some("#007700"), 7),
    entry("highlight.string", "Core", Some("#DD0000"), 7),
    entry("iconv.input_encoding", "iconv", Some(""), 7),
    entry("iconv.internal_encoding", "iconv", Some(""), 7),
    entry("iconv.output_encoding", "iconv", Some(""), 7),
    entry("ignore_repeated_errors", "Core", Some("0"), 7),
    entry("ignore_repeated_source", "Core", Some("0"), 7),
    entry("implicit_flush", "Core", Some("1"), 7),
    entry("input_encoding", "Core", None, 7),
    entry("internal_encoding", "Core", None, 7),
    entry("intl.default_locale", "intl", None, 7),
    entry("intl.error_level", "intl", Some("0"), 7),
    entry("intl.use_exceptions", "intl", Some("0"), 7),
    entry("log_errors", "Core", Some("0"), 7),
    entry("mail.add_x_header", "Core", Some("0"), 6),
    entry("mail.cr_lf_mode", "Core", Some("crlf"), 6).since(80500),
    entry("mail.force_extra_parameters", "Core", None, 6),
    entry("mail.log", "Core", None, 6),
    entry("mail.mixed_lf_and_crlf", "Core", Some("0"), 6),
    entry("max_file_uploads", "Core", Some("20"), 6),
    entry("max_input_time", "Core", Some("-1"), 6),
    entry("max_memory_limit", "Core", Some("-1"), 4).since(80500),
    entry("max_multipart_body_parts", "Core", Some("-1"), 6),
    entry("mysqli.allow_local_infile", "mysqli", Some("0"), 4),
    entry("mysqli.allow_persistent", "mysqli", Some("1"), 4),
    entry("mysqli.default_host", "mysqli", None, 7),
    entry("mysqli.default_port", "mysqli", Some("3306"), 7),
    entry("mysqli.default_pw", "mysqli", None, 7),
    entry("mysqli.default_socket", "mysqli", Some("/tmp/mysql.sock"), 7),
    entry("mysqli.default_user", "mysqli", None, 7),
    entry("mysqli.local_infile_directory", "mysqli", None, 4),
    entry("mysqli.max_links", "mysqli", Some("-1"), 4),
    entry("mysqli.max_persistent", "mysqli", Some("-1"), 4),
    entry("mysqli.rollback_on_cached_plink", "mysqli", Some("0"), 4),
    entry("openssl.cafile", "openssl", None, 2),
    entry("openssl.capath", "openssl", None, 2),
    entry("openssl.libctx", "openssl", Some("custom"), 2),
    entry("output_encoding", "Core", None, 7),
    entry("output_handler", "Core", None, 6),
    entry("phar.cache_list", "Phar", Some(""), 4),
    entry("phar.readonly", "Phar", Some("1"), 7),
    entry("phar.require_hash", "Phar", Some("1"), 7),
    entry("post_max_size", "Core", Some("8M"), 6),
    entry("realpath_cache_size", "Core", Some("4096K"), 4),
    entry("realpath_cache_ttl", "Core", Some("120"), 4),
    entry("register_argc_argv", "Core", Some("0"), 6),
    entry("report_memleaks", "Core", Some("1"), 7),
    entry("report_zend_debug", "Core", Some("0"), 7),
    entry("request_order", "Core", None, 6),
    entry("sendmail_from", "Core", None, 7),
    entry("sendmail_path", "Core", Some("/usr/sbin/sendmail -t -i"), 4),
    entry("session.auto_start", "session", Some("0"), 2),
    entry("session.cache_expire", "session", Some("180"), 7),
    entry("session.cache_limiter", "session", Some("nocache"), 7),
    entry("session.cookie_domain", "session", Some(""), 7),
    entry("session.cookie_httponly", "session", Some("0"), 7),
    entry("session.cookie_lifetime", "session", Some("0"), 7),
    entry("session.cookie_partitioned", "session", Some("0"), 7).since(80500),
    entry("session.cookie_path", "session", Some("/"), 7),
    entry("session.cookie_samesite", "session", Some(""), 7),
    entry("session.cookie_secure", "session", Some("0"), 7),
    entry("session.gc_divisor", "session", Some("100"), 7),
    entry("session.gc_maxlifetime", "session", Some("1440"), 7),
    entry("session.gc_probability", "session", Some("1"), 7),
    entry("session.lazy_write", "session", Some("1"), 7),
    entry("session.name", "session", Some("PHPSESSID"), 7),
    entry("session.referer_check", "session", Some(""), 7),
    entry("session.save_handler", "session", Some("files"), 7),
    entry("session.save_path", "session", Some(""), 7),
    entry("session.serialize_handler", "session", Some("php"), 7),
    entry("session.sid_bits_per_character", "session", Some("4"), 7),
    entry("session.sid_length", "session", Some("32"), 7),
    entry("session.trans_sid_hosts", "standard", Some(""), 7),
    entry("session.trans_sid_tags", "standard", Some("a=href,area=href,frame=src,form="), 7),
    entry("session.upload_progress.cleanup", "session", Some("1"), 2),
    entry("session.upload_progress.enabled", "session", Some("1"), 2),
    entry("session.upload_progress.freq", "session", Some("1%"), 2),
    entry("session.upload_progress.min_freq", "session", Some("1"), 2),
    entry("session.upload_progress.name", "session", Some("PHP_SESSION_UPLOAD_PROGRESS"), 2),
    entry("session.upload_progress.prefix", "session", Some("upload_progress_"), 2),
    entry("session.use_cookies", "session", Some("1"), 7),
    entry("session.use_only_cookies", "session", Some("1"), 7),
    entry("session.use_strict_mode", "session", Some("0"), 7),
    entry("session.use_trans_sid", "session", Some("0"), 7),
    entry("short_open_tag", "Core", Some("1"), 6),
    entry("smtp_port", "Core", Some("25"), 7),
    entry("sqlite3.defensive", "sqlite3", Some("1"), 1),
    entry("sqlite3.extension_dir", "sqlite3", None, 4),
    entry("sys_temp_dir", "Core", None, 4),
    entry("syslog.facility", "Core", Some("LOG_USER"), 4),
    entry("syslog.filter", "Core", Some("no-ctrl"), 7),
    entry("syslog.ident", "Core", Some("php"), 4),
    entry("tidy.clean_output", "tidy", Some("0"), 1),
    entry("tidy.default_config", "tidy", Some(""), 4),
    entry("unserialize_callback_func", "Core", None, 7),
    entry("unserialize_max_depth", "standard", Some("4096"), 7),
    entry("upload_max_filesize", "Core", Some("2M"), 6),
    entry("upload_tmp_dir", "Core", None, 4),
    entry("url_rewriter.hosts", "standard", Some(""), 7),
    entry("url_rewriter.tags", "standard", Some("form="), 7),
    entry("user_agent", "standard", None, 7),
    entry("user_dir", "Core", None, 4),
    entry("user_ini.cache_ttl", "Core", Some("300"), 4),
    entry("user_ini.filename", "Core", Some(".user.ini"), 4),
    entry("variables_order", "Core", Some("EGPCS"), 6),
    entry("xmlrpc_error_number", "Core", Some("0"), 7),
    entry("xmlrpc_errors", "Core", Some("0"), 4),
    entry("zend.detect_unicode", "Core", Some("1"), 7),
    entry("zend.enable_gc", "Core", Some("1"), 7),
    entry("zend.exception_ignore_args", "Core", Some("0"), 7),
    entry("zend.exception_string_param_max_len", "Core", Some("15"), 7),
    entry("zend.max_allowed_stack_size", "Core", Some("0"), 4).since(80300),
    entry("zend.multibyte", "Core", Some("0"), 2),
    entry("zend.reserved_stack_size", "Core", Some("0"), 4).since(80300),
    entry("zend.script_encoding", "Core", None, 7),
    entry("zend.signal_check", "Core", Some("0"), 4),
    entry("zlib.output_compression", "zlib", Some("0"), 7),
    entry("zlib.output_compression_level", "zlib", Some("-1"), 7),
    entry("zlib.output_handler", "zlib", Some(""), 7),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The lookup searches by bytes, so the rows stay sorted and unique, and none repeats a
    /// directive a subsystem parses itself.
    #[test]
    fn registered_directives_are_sorted_and_disjoint() {
        assert!(DIRECTIVES.windows(2).all(|pair| pair[0].directive.name.as_bytes() < pair[1].directive.name.as_bytes()));
        for row in &DIRECTIVES {
            let name = row.directive.name.as_bytes();
            assert!(super::super::core::lookup(name).is_none() && super::super::catalog::lookup(name).is_none());
        }
        assert!(lookup(b"log_errors").is_some() && lookup(b"log_errors\0").is_none() && lookup(b"LOG_ERRORS").is_none());
    }

    /// A directive follows its module and its php version.
    #[test]
    fn registered_directives_follow_modules_and_versions() {
        let row = |name: &[u8]| &DIRECTIVES[lookup(name).unwrap()];
        assert!(visible(row(b"session.name"), 80500, ""));
        assert!(!visible(row(b"zlib.output_compression"), 80500, "curl"));
        assert!(visible(row(b"zlib.output_compression"), 80500, "curl,zlib"));
        assert!(visible(row(b"ffi.enable"), 80500, "ffi"));
        assert!(!visible(row(b"fatal_error_backtraces"), 80400, "") && visible(row(b"disable_classes"), 80400, ""));
    }
}
