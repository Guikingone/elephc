//! Purpose:
//! Holds the request's values of the INI directives no subsystem parses itself
//! (`elephc_builtin_contract::mbstring_abi::ini::registered`).
//!
//! Called from:
//! - `super::CoreIni`, for every name its own catalog does not hold.
//!
//! Key details:
//! - Startup facts (extensions of the binary, php version, web build, `--ini` values) are shared by
//!   every thread; a request keeps only the values it changed, so a reset costs nothing.
//! - A directive whose module the binary lacks does not exist: every operation answers as php does
//!   for an unknown name.

use std::sync::Arc;
use elephc_builtin_contract::mbstring_abi::ini::registered::{
    lookup, visible, Registered, DIRECTIVES, MODULES_ARGUMENT, VERSION_ARGUMENT, WEB_ARGUMENT,
};
use super::IniString;

/// What the build decided, unchanged for the life of the process.
struct Startup { modules: String, version: u32, web: bool, values: Vec<(usize, Vec<u8>)> }

/// The startup values and the changes of one request.
#[derive(Clone)]
pub(super) struct RegisteredIni { startup: Arc<Startup>, changed: Vec<(usize, Option<IniString>)> }

/// One directive as `ini_get_all()` and `phpinfo()` list it.
pub(super) struct Row { pub(super) name: &'static str, pub(super) access: u8, pub(super) global: Option<IniString>, pub(super) local: Option<IniString> }

impl RegisteredIni {
    /// Reads the build's facts and the last `--ini` value of each directive.
    pub(super) fn new(overrides: &[(Vec<u8>, Vec<u8>)]) -> Self {
        let text = |wanted: &str| overrides.iter().rev().find(|(name, _)| name == wanted.as_bytes())
            .map(|(_, value)| String::from_utf8_lossy(value).into_owned());
        let mut values: Vec<(usize, Vec<u8>)> = Vec::new();
        for (name, value) in overrides {
            let Some(index) = lookup(name) else { continue };
            values.retain(|(held, _)| *held != index);
            values.push((index, value.clone()));
        }
        Self {
            startup: Arc::new(Startup {
                modules: text(MODULES_ARGUMENT).unwrap_or_default(),
                version: text(VERSION_ARGUMENT).and_then(|value| value.parse().ok()).unwrap_or(u32::MAX - 1),
                web: text(WEB_ARGUMENT).is_some(),
                values,
            }),
            changed: Vec::new(),
        }
    }

    /// Resolves a directive this binary has.
    fn find(&self, name: &[u8]) -> Option<(usize, &'static Registered)> {
        let index = lookup(name)?;
        let row = &DIRECTIVES[index];
        visible(row, self.startup.version, &self.startup.modules).then_some((index, row))
    }

    /// The value the process started with; `None` is php's null.
    fn global(&self, index: usize) -> Option<IniString> {
        if let Some((_, value)) = self.startup.values.iter().find(|(held, _)| *held == index) {
            return Some(IniString::interned(value));
        }
        let directive = &DIRECTIVES[index].directive;
        // The console flushes after every write, a web server does not.
        if self.startup.web && directive.name == "implicit_flush" { return Some(IniString::interned(b"0")); }
        directive.default.map(|value| IniString::interned(value.as_bytes()))
    }

    /// The value the request sees.
    fn local(&self, index: usize) -> Option<IniString> {
        self.changed.iter().find(|(held, _)| *held == index).map_or_else(|| self.global(index), |(_, value)| value.clone())
    }

    /// `ini_get()`: a null value reads as an empty string, an unknown name as `None`.
    pub(super) fn get(&self, name: &[u8]) -> Option<IniString> {
        let (index, _) = self.find(name)?;
        Some(self.local(index).unwrap_or_else(|| IniString::new(b"")).scalar_result())
    }

    /// `ini_set()`: the previous value, or `None` when php refuses the change.
    pub(super) fn set(&mut self, name: &[u8], value: IniString) -> Option<IniString> {
        let (index, row) = self.find(name)?;
        if row.directive.access & 1 == 0 || !accepts(row, &value) { return None; }
        let previous = self.get(name);
        self.changed.retain(|(held, _)| *held != index);
        self.changed.push((index, Some(value)));
        previous
    }

    /// `ini_restore()`: forgets the request's change, except for a directive php registers without
    /// an update handler, which it cannot restore before the request ends.
    pub(super) fn restore(&mut self, name: &[u8]) {
        if name.starts_with(b"highlight.") || NO_HANDLER.contains(&name) { return; }
        if let Some((index, _)) = self.find(name) { self.changed.retain(|(held, _)| *held != index); }
    }

    /// Forgets every change at the end of a request.
    pub(super) fn reset(&mut self) { self.changed.clear(); }

    /// The directives of this binary in name order, those of `module` alone when it is given.
    pub(super) fn rows(&self, module: Option<&[u8]>) -> Vec<Row> {
        DIRECTIVES.iter().enumerate()
            .filter(|(_, row)| visible(row, self.startup.version, &self.startup.modules))
            .filter(|(_, row)| module.is_none_or(|module| row.module.to_ascii_lowercase().as_bytes() == module))
            .map(|(index, row)| Row {
                name: row.directive.name, access: row.directive.access,
                global: self.global(index), local: self.local(index),
            })
            .collect()
    }
}

/// The directives php changes without running any handler, `highlight.*` apart.
const NO_HANDLER: [&[u8]; 8] = [b"SMTP", b"date.default_latitude", b"date.default_longitude", b"date.sunrise_zenith",
    b"date.sunset_zenith", b"gd.jpeg_ignore_warning", b"sendmail_from", b"smtp_port"];

/// What php reports about a run-time change of `name` to `value`, with its severity: the
/// deprecated directives, and the sizes a fiber cannot have.
pub(crate) fn notice(name: &[u8], value: &[u8]) -> Option<(u32, String)> {
    let index = lookup(name)?;
    let text = DIRECTIVES[index].directive.name;
    match text {
        "report_memleaks" => Some((8192, format!("ini_set(): Directive '{text}' is deprecated"))),
        "iconv.input_encoding" | "iconv.output_encoding" | "iconv.internal_encoding" if !value.is_empty() =>
            Some((8192, format!("ini_set(): Use of {text} is deprecated"))),
        "fiber.stack_size" if super::ini::numeric::quantity(value).0 < 0 =>
            Some((2, "fiber.stack_size must be a positive number".to_string())),
        _ => None,
    }
}

/// The values php's own handlers refuse at run time.
fn accepts(row: &Registered, value: &[u8]) -> bool {
    match row.directive.name {
        // OnUpdateDefaultCharset / OnUpdateDefaultMimeType: the value goes into a header line.
        "default_charset" | "default_mimetype" => !value.iter().any(|byte| matches!(byte, 0 | b'\r' | b'\n')),
        // Without `zend.multibyte` php refuses every script encoding.
        "zend.script_encoding" => false,
        "arg_separator.output" => !value.is_empty(),
        "syslog.filter" => [b"all".as_slice(), b"no-ctrl", b"ascii", b"raw"].contains(&value),
        // OnUpdateLongGEZero.
        "bcmath.scale" | "zend.exception_string_param_max_len" | "fiber.stack_size" =>
            super::ini::numeric::quantity(value).0 >= 0,
        _ => true,
    }
}
