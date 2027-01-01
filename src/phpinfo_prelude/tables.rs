//! Purpose:
//! Holds what `phpinfo()` says that the running program cannot ask: module descriptions, the
//! versions of the linked libraries, the page style, credits and license.
//!
//! Called from:
//! - `super::inject_if_used` and `super::build`.
//!
//! Key details:
//! - Library versions are those of the packages elephc links, never php's own.
//! - [`modules`] describes every module elephc can load; the page prints the loaded ones only.
//! - One block per module: `#name`, then the lines `__elephc_phpinfo_lines` lays out.

use crate::native_deps::version as package_version;
use crate::php_version::PhpVersion;
use elephc_builtin_contract::mbstring_abi::regex::ONIGURUMA_VERSION;

/// The start of the page, up to its title: php's style sheet.
const HTML_HEAD: &str = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Transitional//EN" "DTD/xhtml1-transitional.dtd">
<html xmlns="http://www.w3.org/1999/xhtml"><head>
<style type="text/css">
body {background-color: #fff; color: #222; font-family: sans-serif;}
table {border-collapse: collapse; width: 934px; margin: 1em auto; text-align: left;}
.center {text-align: center;}
td, th {border: 1px solid #666; font-size: 75%; vertical-align: baseline; padding: 4px 5px;}
h1 {font-size: 150%;}
h2 {font-size: 125%;}
h2 > a {color: inherit; text-decoration: none;}
.e {background-color: #dde; width: 300px; font-weight: bold;}
.h {background-color: #aac; font-weight: bold;}
.v {background-color: #eee; max-width: 300px; overflow-x: auto; word-wrap: break-word;}
.v i {color: #888;}
pre {width: 934px; margin: 1em auto; text-align: left;}
@media (prefers-color-scheme: dark) {
  body {background: #222; color: #ddd;}
  .e {background-color: #335;}
  .h {background-color: #447;}
  .v {background-color: #333;}
}
</style>
"#;

/// Everything before the first table of the page.
pub(super) fn html_open(php: &str) -> String {
    format!(
        "{HTML_HEAD}<title>PHP {php} - phpinfo()</title><meta name=\"ROBOTS\" content=\"NOINDEX,NOFOLLOW,NOARCHIVE\" /></head>\n<body><div class=\"center\">\n"
    )
}

/// The directives php shows as `On` or `Off`, each between spaces.
pub(super) const BOOLEANS: &str = " allow_url_fopen allow_url_include auto_globals_jit display_startup_errors enable_dl \
    enable_post_data_reading expose_php fatal_error_backtraces file_uploads html_errors \
    ignore_repeated_errors ignore_repeated_source ignore_user_abort implicit_flush log_errors \
    mail.add_x_header mail.mixed_lf_and_crlf register_argc_argv report_memleaks report_zend_debug \
    short_open_tag xmlrpc_errors zend.detect_unicode zend.enable_gc zend.exception_ignore_args \
    zend.multibyte zend.signal_check gd.jpeg_ignore_warning intl.use_exceptions \
    mbstring.encoding_translation mbstring.strict_detection mysqli.allow_local_infile \
    mysqli.allow_persistent mysqli.rollback_on_cached_plink pcre.jit pgsql.allow_persistent \
    pgsql.auto_reset_persistent pgsql.ignore_notice pgsql.log_notice phar.readonly \
    phar.require_hash session.auto_start session.cookie_httponly session.cookie_partitioned \
    session.cookie_secure session.lazy_write session.upload_progress.cleanup \
    session.upload_progress.enabled session.use_cookies session.use_only_cookies \
    session.use_strict_mode session.use_trans_sid sqlite3.defensive assert.active assert.bail \
    assert.exception assert.warning auto_detect_line_endings tidy.clean_output opcache.dups_fix \
    opcache.enable opcache.enable_cli opcache.enable_file_override \
    opcache.file_cache_consistency_checks opcache.file_cache_only opcache.file_cache_read_only \
    opcache.huge_code_pages opcache.protect_memory opcache.record_warnings opcache.revalidate_path \
    opcache.save_comments opcache.use_cwd opcache.validate_permission opcache.validate_root \
    opcache.validate_timestamps zlib.output_compression ";

/// Who wrote the implementation this binary runs on.
pub(super) const CREDITS: &str = "!elephc\nCompiler and runtime => The elephc contributors\nSource => https://github.com/illegalstudio/elephc";

/// The interfaces and classes of the SPL module.
const SPL_INTERFACES: &str = "OuterIterator, RecursiveIterator, SeekableIterator, SplObserver, SplSubject";
const SPL_CLASSES: &str = "AppendIterator, ArrayIterator, ArrayObject, BadFunctionCallException, \
    BadMethodCallException, CachingIterator, CallbackFilterIterator, DirectoryIterator, \
    DomainException, EmptyIterator, FilesystemIterator, FilterIterator, GlobIterator, \
    InfiniteIterator, InvalidArgumentException, IteratorIterator, LengthException, \
    LimitIterator, LogicException, MultipleIterator, NoRewindIterator, OutOfBoundsException, \
    OutOfRangeException, OverflowException, ParentIterator, RangeException, \
    RecursiveArrayIterator, RecursiveCachingIterator, RecursiveCallbackFilterIterator, \
    RecursiveDirectoryIterator, RecursiveFilterIterator, RecursiveIteratorIterator, \
    RecursiveRegexIterator, RecursiveTreeIterator, RegexIterator, RuntimeException, \
    SplDoublyLinkedList, SplFileInfo, SplFileObject, SplFixedArray, SplHeap, SplMinHeap, \
    SplMaxHeap, SplObjectStorage, SplPriorityQueue, SplQueue, SplStack, SplTempFileObject, \
    UnderflowException, UnexpectedValueException";

/// The algorithms of `hash_algos()`.
const HASH_ENGINES: &str = "md2 md4 md5 sha1 sha224 sha256 sha384 sha512/224 sha512/256 sha512 sha3-224 sha3-256 \
    sha3-384 sha3-512 ripemd128 ripemd160 ripemd256 ripemd320 whirlpool tiger128,3 tiger160,3 \
    tiger192,3 tiger128,4 tiger160,4 tiger192,4 snefru snefru256 gost gost-crypto adler32 \
    crc32 crc32b crc32c fnv132 fnv1a32 fnv164 fnv1a64 joaat murmur3a murmur3c murmur3f xxh32 \
    xxh64 xxh3 xxh128 haval128,3 haval160,3 haval192,3 haval224,3 haval256,3 haval128,4 \
    haval160,4 haval192,4 haval224,4 haval256,4 haval128,5 haval160,5 haval192,5 haval224,5 \
    haval256,5";

/// The license of the runtime every compiled program carries.
pub(super) fn license(html: bool) -> String {
    let text = include_str!("../../LICENSE").trim_end();
    if html {
        format!("<p>\n{}\n</p>\n", text.replace('"', "&quot;").replace("\n\n", "\n</p>\n<p>\n"))
    } else {
        format!("{text}\n")
    }
}

/// The build facts of the general section, after the `System` row.
pub(super) fn general(target: &str, web: bool, version: PhpVersion) -> String {
    let api = match version.version_id() / 100 {
        802 => 20220829,
        803 => 20230831,
        804 => 20240924,
        _ => 20250925,
    };
    let sapi = if web { "Built-in HTTP server" } else { "Command Line Interface" };
    format!(
        "Build System => {target}\nBuild Provider => elephc\nCompiler => elephc {compiler}\nServer API => {sapi}\n\
         Virtual Directory Support => disabled\nConfiguration File (php.ini) Path => \n\
         Loaded Configuration File => (none)\nScan this dir for additional .ini files => (none)\n\
         Additional .ini files parsed => (none)\nPHP API => {api}\nPHP Extension => {api}\n\
         Zend Extension => 4{api}\nZend Extension Build => API4{api},NTS\nPHP Extension Build => API{api},NTS\n\
         PHP Integer Size => 64 bits\nDebug Build => no\nThread Safety => disabled\n\
         Zend Signal Handling => disabled\nZend Memory Manager => disabled\n\
         Zend Multibyte Support => provided by mbstring\nZend Max Execution Timers => disabled\n\
         IPv6 Support => enabled\nDTrace Support => disabled",
        compiler = env!("CARGO_PKG_VERSION"),
    )
}

/// The version of the package elephc links under `name`.
fn library(name: &str) -> &'static str {
    package_version(name, None).map_or("unknown", |package| package.version)
}

/// The text of a PHP constant the catalog defines.
fn constant(name: &str) -> &'static str {
    use elephc_builtin_contract::{lookup_constant, ConstValue};
    match lookup_constant(name).map(|constant| constant.value) {
        Some(ConstValue::Str(text)) => text,
        _ => "unknown",
    }
}

/// The description of every module elephc can load, as one text.
pub(super) fn modules(php: &str, target: &str) -> String {
    // The managed pcre2 package has no JIT on iOS, which forbids writable code pages.
    let jit = if target.starts_with("ios") { "disabled" } else { "enabled" };
    let (xml, icu, sqlite) = (library("libxml2"), library("icu"), SQLITE_VERSION);
    let blocks: Vec<(&str, String)> = vec![
        ("bcmath", "BCMath support => enabled".into()),
        ("calendar", "Calendar support => enabled".into()),
        ("Core", format!("PHP Version => {php}")),
        ("ctype", "ctype functions => enabled".into()),
        ("curl", "cURL support => enabled".into()),
        ("date", "date/time support => enabled\nTimezone Database => internal".into()),
        ("dom", format!("DOM/XML => enabled\nDOM/XML API Version => 20031129\nlibxml Version => {xml}\n\
            HTML Support => enabled\nXPath Support => enabled\nXPointer Support => enabled\n\
            Schema Support => enabled\nRelaxNG Support => enabled")),
        ("exif", "EXIF Support => enabled\nSupported EXIF Version => 0220\nSupported filetypes => JPEG, TIFF".into()),
        ("FFI", "FFI support => enabled".into()),
        ("ffi", "FFI support => enabled".into()),
        ("fileinfo", format!("fileinfo support => enabled\nlibmagic => {}", library("libmagic"))),
        ("filter", "Input Validation and Filtering => enabled".into()),
        ("ftp", "FTP support => enabled\nFTPS support => enabled".into()),
        ("gd", "GD Support => enabled".into()),
        ("gmp", format!("gmp support => enabled\nGMP version => {}", library("gmp"))),
        ("hash", format!("hash support => enabled\nHashing Engines => {HASH_ENGINES} \n-\nMHASH support => Enabled\nMHASH API Version => Emulated Support")),
        ("iconv", "iconv support => enabled".into()),
        ("intl", format!("Internationalization support => enabled\nICU version => {icu}\nICU Data version => {icu}")),
        ("json", "json support => enabled".into()),
        ("libxml", format!("libXML support => active\nlibXML Compiled Version => {xml}\nlibXML Loaded Version => {xml}\nlibXML streams => enabled")),
        ("mbstring", format!("Multibyte Support => enabled\nMultibyte string engine => libmbfl\n\
            HTTP input encoding translation => disabled\n-\n\
            !mbstring extension makes use of \"streamable kanji code filter and converter\", which is distributed under the GNU Lesser General Public License version 2.1.\n-\n\
            Multibyte (japanese) regex support => enabled\nMultibyte regex (oniguruma) version => {ONIGURUMA_VERSION}")),
        ("mysqli", "MysqlI Support => enabled".into()),
        ("openssl", format!("OpenSSL support => enabled\nOpenSSL Library Version => OpenSSL {}", library("openssl-crypto"))),
        ("pcntl", "pcntl support => enabled".into()),
        ("pcre", format!("PCRE (Perl Compatible Regular Expressions) Support => enabled\nPCRE Library Version => {}\nPCRE JIT Support => {jit}", constant("PCRE_VERSION"))),
        ("PDO", "PDO support => enabled".into()),
        ("pgsql", format!("PostgreSQL Support => enabled\nPostgreSQL (libpq) Version => {}\nMultibyte character support => enabled", library("libpq"))),
        ("Phar", "Phar: PHP Archive support => enabled\nPhar API version => 1.1.1\n\
            Phar-based phar archives => enabled\nTar-based phar archives => enabled\n\
            ZIP-based phar archives => enabled\ngzip compression => enabled\nbzip2 compression => enabled\n\
            Native OpenSSL support => enabled".into()),
        ("posix", "POSIX support => enabled".into()),
        ("random", format!("Version => {php}")),
        ("readline", "Readline Support => enabled".into()),
        ("Reflection", "Reflection => enabled".into()),
        ("session", "Session Support => enabled\nRegistered save handlers => files user \nRegistered serializer handlers => php_serialize php php_binary ".into()),
        ("SimpleXML", "SimpleXML support => enabled\nSchema support => enabled".into()),
        ("sodium", format!("sodium support => enabled\nlibsodium headers version => {0}\nlibsodium library version => {0}", library("libsodium"))),
        ("SPL", format!("SPL support => enabled\nInterfaces => {SPL_INTERFACES}\nClasses => {SPL_CLASSES}")),
        ("sqlite3", format!("SQLite3 support => enabled\nSQLite Library => {sqlite}")),
        ("standard", "Dynamic Library Support => disabled".into()),
        ("sysvmsg", "sysvmsg support => enabled".into()),
        ("sysvsem", "sysvsem support => enabled".into()),
        ("sysvshm", "sysvshm support => enabled".into()),
        ("tidy", format!("Tidy support => enabled\nlibTidy Version => {}", library("libtidy"))),
        ("tokenizer", "Tokenizer Support => enabled".into()),
        ("uri", "URI support => active".into()),
        ("xml", format!("XML Support => active\nXML Namespace Support => active\nlibxml2 Version => {xml}")),
        ("xmlreader", "XMLReader => enabled".into()),
        ("xmlwriter", "XMLWriter => enabled".into()),
        ("Zend OPcache", "Opcode Caching => Disabled\nOptimization => Disabled\nSHM Cache => Disabled\n\
            File Cache => Disabled\nJIT => Disabled\nStartup Failed => The program is compiled ahead of time".into()),
        ("zip", format!("Zip => enabled\nLibzip version => {}", library("libzip"))),
        ("zlib", format!("ZLib Support => enabled\nStream Wrapper => compress.zlib://\nStream Filter => zlib.inflate, zlib.deflate\nCompiled Version => {0}\nLinked Version => {0}", library("zlib"))),
    ];
    blocks.into_iter().map(|(name, lines)| format!("\n#{name}\n{lines}")).collect()
}

/// The SQLite release the PDO and SQLite3 bridges compile in.
const SQLITE_VERSION: &str = "3.54.1";

#[cfg(test)]
mod tests {
    use super::*;

    /// A module the page cannot describe lands under "Additional Modules", where php lists none of
    /// these: every extension a program can have without a bridge needs its section.
    #[test]
    fn every_complete_surface_module_has_a_section() {
        let text = format!("\n{}", modules("8.5.0", "macos-aarch64"));
        for module in elephc_builtin_contract::complete_surface_modules() {
            let name = module.display_name();
            assert!(
                text.contains(&format!("\n#{name}\n")) || text.starts_with(&format!("\n{name}\n")),
                "phpinfo() has no section for {name}"
            );
        }
    }

    /// iOS has no PCRE2 JIT, every other target does.
    #[test]
    fn pcre_jit_follows_the_target() {
        assert!(modules("8.5.0", "linux-x86_64").contains("PCRE JIT Support => enabled"));
        assert!(modules("8.5.0", "ios-arm64").contains("PCRE JIT Support => disabled"));
    }
}
