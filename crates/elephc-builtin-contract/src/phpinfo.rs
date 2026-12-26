//! Purpose:
//! Renders the deterministic compile-time `phpinfo()` table shared by AOT and eval.
//!
//! Called from:
//! - `crate::builtins::system::phpinfo` and Magician's eval `phpinfo` implementation.
//!
//! Key details:
//! - The renderer must stay dependency-neutral: callers pass the selected PHP version,
//!   target, SAPI, linked extensions, directives, environment rows, and the pinned
//!   libmagic version.
//! - The fileinfo module row is rendered only when the build linked the extension, matching
//!   `extension_loaded('fileinfo')`.

use std::fmt::Write;

/// Compile-time values one `phpinfo()` table renders.
pub struct PhpinfoTable<'a> {
    /// Reported `PHP_VERSION`.
    pub php_version: &'a str,
    /// Reported `System` value, normally the target triple.
    pub system: &'a str,
    /// Reported `Server API` value.
    pub server_api: &'a str,
    /// Effective loaded extension names.
    pub extensions: &'a [String],
    /// Configuration directives, already merged with compile-time `--ini` overrides.
    pub directives: &'a [(String, String)],
    /// Compile-time environment rows.
    pub environment: &'a [(String, String)],
    /// Pinned libmagic version of the managed fileinfo package.
    pub libmagic_version: &'a str,
}

/// Renders a stable plain-text PHP-style information table.
pub fn render(table: &PhpinfoTable<'_>) -> String {
    let mut out = String::new();
    out.push_str("phpinfo()\n\n");
    let _ = writeln!(out, "PHP Version => {}", table.php_version);
    let _ = writeln!(out);
    let _ = writeln!(out, "System => {}", table.system);
    let _ = writeln!(out, "Server API => {}", table.server_api);
    let _ = writeln!(out, "Virtual Directory Support => disabled");
    let _ = writeln!(out, "Configuration File (php.ini) Path => ");
    let _ = writeln!(out, "Loaded Configuration File => (none)");
    let _ = writeln!(out, "Scan this dir for additional .ini files => (none)");
    let _ = writeln!(out, "Additional .ini files parsed => (none)");
    let _ = writeln!(out, "Thread Safety => disabled");
    let _ = writeln!(out, "Zend Signal Handling => enabled");
    let _ = writeln!(out, "Zend Memory Manager => enabled");
    let _ = writeln!(out, "Zend Multibyte Support => provided by mbstring");
    let _ = writeln!(out, "IPv6 Support => enabled");
    let _ = writeln!(out, "DTrace Support => disabled");
    let _ = writeln!(
        out,
        "Registered PHP Streams => https, ftps, compress.zlib, php, file, glob, data, http, ftp, phar, zip"
    );
    let _ = writeln!(
        out,
        "Registered Stream Socket Transports => tcp, udp, unix, udg, ssl, tls, tlsv1.0, tlsv1.1, tlsv1.2, tlsv1.3"
    );
    let _ = writeln!(
        out,
        "Registered Stream Filters => zlib.*, string.rot13, string.toupper, string.tolower, convert.*, consumed, dechunk"
    );
    out.push('\n');

    render_configuration(&mut out, table.directives);
    // Mirror `extension_loaded('fileinfo')`: report the module only when this build linked it.
    if has_extension(table.extensions, "fileinfo") {
        render_fileinfo(&mut out, table.libmagic_version);
    }
    render_extensions(&mut out, table.extensions);
    render_environment(&mut out, table.environment);
    out
}

/// Head of the page a web SAPI prints, up to the first table.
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

/// End of the page [`render_html`] opens.
pub const HTML_TAIL: &str = "</div></body></html>";

/// Escapes text for an HTML element, as php escapes every value it lists.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            other => out.push(other),
        }
    }
    out
}

/// Renders the page header a web SAPI prints for `phpinfo(0)` too, inside an open document.
pub fn render_html_header(php_version: &str) -> String {
    let version = escape(php_version);
    format!(
        "{HTML_HEAD}<title>PHP {version} - phpinfo()</title><meta name=\"ROBOTS\" content=\"NOINDEX,NOFOLLOW,NOARCHIVE\" /></head>\n<body><div class=\"center\">\n<table>\n<tr class=\"h\"><td>\n<h1 class=\"p\">PHP Version {version}</h1>\n</td></tr>\n</table>\n"
    )
}

/// Lays the plain-text report `text` out as the page a web SAPI prints, without its end
/// ([`HTML_TAIL`]): a `name => value` line is a table row, any other line a heading or a list.
pub fn render_html(php_version: &str, text: &str) -> String {
    let mut out = render_html_header(php_version);
    let mut in_table = false;
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    for (index, line) in lines.iter().enumerate() {
        if *line == "phpinfo()" || line.starts_with("PHP Version => ") {
            continue;
        }
        if let Some((name, value)) = line.split_once(" => ") {
            if !in_table {
                out.push_str("<table>\n");
                in_table = true;
            }
            let value = if value == "no value" { "<i>no value</i>".to_string() } else { escape(value) };
            let _ = writeln!(out, "<tr><td class=\"e\">{} </td><td class=\"v\">{value} </td></tr>", escape(name));
            continue;
        }
        if in_table {
            out.push_str("</table>\n");
            in_table = false;
        }
        let previous = if index == 0 { "" } else { lines[index - 1] };
        if previous == "Loaded Modules" {
            let _ = writeln!(out, "<table>\n<tr><td class=\"v\">{}</td></tr>\n</table>", escape(line));
        } else if *line == "Configuration" {
            out.push_str("<h1>Configuration</h1>\n");
        } else {
            let anchor = escape(&line.to_ascii_lowercase().replace(' ', "_"));
            let _ = writeln!(
                out,
                "<h2><a name=\"module_{anchor}\" href=\"#module_{anchor}\">{}</a></h2>",
                escape(line)
            );
        }
    }
    if in_table {
        out.push_str("</table>\n");
    }
    out
}

/// Reports whether `extensions` names `extension`, case-insensitively.
fn has_extension(extensions: &[String], extension: &str) -> bool {
    extensions.iter().any(|name| name.eq_ignore_ascii_case(extension))
}

/// Renders directives grouped by their dotted prefix, with Core first.
fn render_configuration(out: &mut String, directives: &[(String, String)]) {
    out.push_str("Configuration\n");
    let mut groups: Vec<(String, Vec<&(String, String)>)> = Vec::new();
    for directive in directives {
        let group = directive
            .0
            .split_once('.')
            .map(|(prefix, _)| prefix)
            .unwrap_or("Core");
        match groups.iter_mut().find(|(name, _)| name == group) {
            Some((_, entries)) => entries.push(directive),
            None => groups.push((group.to_string(), vec![directive])),
        }
    }
    groups.sort_by_key(|(name, _)| (name != "Core", name.clone()));
    for (name, entries) in groups {
        let _ = writeln!(out, "{name}");
        for (key, value) in entries {
            let value = if value.is_empty() { "no value" } else { value };
            let _ = writeln!(out, "{key} => {value}");
        }
    }
    out.push('\n');
}

/// Renders the fileinfo module section for a build that linked the extension.
fn render_fileinfo(out: &mut String, libmagic_version: &str) {
    out.push_str("fileinfo\n");
    out.push_str("fileinfo support => enabled\n");
    let _ = writeln!(out, "libmagic => {libmagic_version}");
    out.push('\n');
}

/// Renders the effective loaded-module list.
fn render_extensions(out: &mut String, extensions: &[String]) {
    out.push_str("Loaded Modules\n");
    let names: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let _ = writeln!(out, "{}", names.join(", "));
    out.push('\n');
}

/// Renders the compile-time environment rows.
fn render_environment(out: &mut String, environment: &[(String, String)]) {
    out.push_str("Environment\n");
    for (key, value) in environment {
        let _ = writeln!(out, "{key} => {value}");
    }
    out.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table keeps the fileinfo row, merged directives, and every loaded module.
    #[test]
    fn render_includes_modules_configuration_and_environment() {
        let directives = vec![
            ("display_errors".to_string(), "On".to_string()),
            ("pcre.backtrack_limit".to_string(), "1000000".to_string()),
            ("date.timezone".to_string(), "UTC".to_string()),
        ];
        let extensions = vec!["Core".to_string(), "SPL".to_string(), "fileinfo".to_string()];
        let environment = vec![("ELEPHC_TARGET".to_string(), "linux-x86_64".to_string())];
        let text = render(&PhpinfoTable {
            php_version: "8.5.0",
            system: "linux-x86_64",
            server_api: "Command Line Interface",
            extensions: &extensions,
            directives: &directives,
            environment: &environment,
            libmagic_version: "5.46",
        });
        assert!(text.contains("PHP Version => 8.5.0"));
        assert!(text.contains("System => linux-x86_64"));
        assert!(text.contains("Core\ndisplay_errors => On"));
        assert!(text.contains("pcre\npcre.backtrack_limit => 1000000"));
        assert!(text.contains("date\ndate.timezone => UTC"));
        assert!(text.contains("fileinfo support => enabled"));
        assert!(text.contains("libmagic => 5.46"));
        assert!(text.contains("Loaded Modules\nCore, SPL, fileinfo"));
        assert!(text.contains("Environment\nELEPHC_TARGET => linux-x86_64"));
    }

    /// The page holds every row and heading of the text, escaped, in balanced tables.
    #[test]
    fn render_html_lays_out_the_text_report() {
        let text = "phpinfo()\n\nPHP Version => 8.5.10\n\nSystem => <x>\n\nConfiguration\nCore\na.b => no value\n\nLoaded Modules\nCore, SPL\n\nEnvironment\nA => 1\n\n";
        let page = render_html("8.5.10", text) + HTML_TAIL;
        assert!(page.starts_with("<!DOCTYPE html"));
        for part in [
            "<title>PHP 8.5.10 - phpinfo()</title>",
            "<h1 class=\"p\">PHP Version 8.5.10</h1>",
            "<tr><td class=\"e\">System </td><td class=\"v\">&lt;x&gt; </td></tr>",
            "<h1>Configuration</h1>",
            "<h2><a name=\"module_core\" href=\"#module_core\">Core</a></h2>",
            "<td class=\"v\"><i>no value</i> </td>",
            "<tr><td class=\"v\">Core, SPL</td></tr>",
        ] {
            assert!(page.contains(part), "missing {part} in {page}");
        }
        assert_eq!(page.matches("<table>").count(), page.matches("</table>").count());
        assert!(page.ends_with("</div></body></html>"));
    }

    /// A build that did not link fileinfo omits the module from the section and the list.
    #[test]
    fn render_omits_an_unlinked_fileinfo_module() {
        let extensions = vec!["Core".to_string(), "SPL".to_string()];
        let text = render(&PhpinfoTable {
            php_version: "8.5.0",
            system: "linux-x86_64",
            server_api: "Command Line Interface",
            extensions: &extensions,
            directives: &[],
            environment: &[],
            libmagic_version: "5.46",
        });
        assert!(!text.contains("fileinfo support => enabled"));
        assert!(text.contains("Loaded Modules\nCore, SPL"));
    }
}
