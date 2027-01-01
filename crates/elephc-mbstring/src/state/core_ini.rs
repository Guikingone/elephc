//! Purpose:
//! Owns the raw and parsed Core INI values used by mbstring query parsing.
//!
//! Called from:
//! - Shared request initialization, Core INI operations, and the V5 query provider.
//!
//! Key details:
//! - Startup validates quantities once; query callbacks read the resulting signed limits.
//! - Runtime changes respect access masks and preserve leased PHP string identities.
//! - Request reset restores the configured global values, including display_errors.

use elephc_builtin_contract::mbstring_abi::ini::{core::{lookup, Key, DIRECTIVES, REGISTRATION_ORDER}, registered::core_module};
use crate::{arrays::{ArrayGraph, Key as ArrayKey, Value}, coercion::Diagnostic};
use super::{registered_ini::RegisteredIni, IniString, ini::numeric};

/// One request's raw Core settings and their already-validated parser values.
#[derive(Clone)]
pub struct CoreIni {
    global: [IniString; DIRECTIVES.len()],
    local: [IniString; DIRECTIVES.len()],
    max_variables: i64,
    max_nesting: i64,
    display_errors: u8,
    registered: RegisteredIni,
}

impl Default for CoreIni {
    /// Installs the catalog's non-null PHP defaults before any startup overrides.
    fn default() -> Self {
        let global = std::array::from_fn(|index| IniString::interned(DIRECTIVES[index].default.unwrap().as_bytes()));
        let max_variables = numeric::quantity(&global[Key::MaxVariables as usize]).0;
        let max_nesting = numeric::quantity(&global[Key::MaxNesting as usize]).0;
        let display_errors = numeric::display_errors(&global[Key::DisplayErrors as usize]);
        Self { local: global.clone(), global, max_variables, max_nesting, display_errors, registered: RegisteredIni::new(&[]) }
    }
}

impl CoreIni {
    /// Applies final raw overrides in registration order, retaining defaults after rejected values.
    pub fn with_overrides(overrides: &[(Vec<u8>, Vec<u8>)]) -> (Self, Vec<Diagnostic>) {
        let mut state = Self { registered: RegisteredIni::new(overrides), ..Self::default() };
        let mut diagnostics = Vec::new();
        for key in REGISTRATION_ORDER {
            let directive = &DIRECTIVES[key as usize];
            let Some((_, value)) = overrides.iter().rev().find(|(name, _)| name == directive.name.as_bytes()) else { continue; };
            let accepted = match key {
                Key::Separators => !value.is_empty(),
                Key::FilterDefault | Key::FilterFlags | Key::OutputBuffering | Key::HtmlErrors => true,
                // The compiler drops an invalid zone name from the startup overrides.
                Key::DateTimezone | Key::SocketTimeout => true,
                // php-src's OnUpdateLong/OnUpdateJit accept any text; the shim parses the raw value.
                Key::PcreBacktrackLimit | Key::PcreJit | Key::PcreRecursionLimit => true,
                // OnSetPrecision stores any text at startup; a value below -1 falls back to the default.
                Key::Precision | Key::SerializePrecision => atoi(value) >= -1,
                Key::DisplayErrors => { state.display_errors = numeric::display_errors(value); true },
                // `open_basedir`: any string is a legal value (php validates the paths only
                // against real file access); empty means "no restriction" and stays valid.
                Key::OpenBaseDir => true,
                Key::MaxNesting | Key::MaxVariables => {
                    let (parsed, warning) = numeric::quantity(value);
                    if let Some(warning) = warning {
                        let mut message = format!("Invalid \"{}\" setting. ", directive.name).into_bytes();
                        message.extend_from_slice(&warning);
                        diagnostics.push(Diagnostic { level: 2, message });
                    }
                    if parsed < 0 { false } else {
                        if key == Key::MaxNesting { state.max_nesting = parsed; } else { state.max_variables = parsed; }
                        true
                    }
                },
            };
            if accepted {
                state.global[key as usize] = IniString::interned(value);
                state.local[key as usize] = state.global[key as usize].clone();
            }
        }
        (state, diagnostics)
    }

    /// Returns one independently retained raw local string, or None for an unknown exact name.
    pub fn get(&self, name: &[u8]) -> Option<IniString> {
        match lookup(name) {
            Some(key) => Some(self.local[key as usize].scalar_result()),
            None => self.registered.get(name),
        }
    }

    /// Applies a permitted runtime setting and returns its previous exact string identity.
    pub fn set(&mut self, name: &[u8], value: IniString) -> Option<IniString> {
        let Some(key) = lookup(name) else { return self.registered.set(name, value) };
        if DIRECTIVES[key as usize].access & 1 == 0 { return None; }
        // Only display_errors derives a parsed mode; every other Core directive stores its
        // raw string as given.
        if key == Key::DisplayErrors {
            self.display_errors = numeric::display_errors(&value);
        }
        // php's OnSetPrecision refuses anything below -1, and `ini_set()` answers false.
        if matches!(key, Key::Precision | Key::SerializePrecision) && atoi(&value) < -1 { return None; }
        Some(std::mem::replace(&mut self.local[key as usize], value).scalar_result())
    }

    /// Restores a user-modifiable setting to its startup string and parsed value.
    pub fn restore(&mut self, name: &[u8]) {
        match lookup(name) {
            Some(key) => { self.set(name, self.global[key as usize].clone()); },
            None => self.registered.restore(name),
        }
    }

    /// Restores request-local mutations while retaining validated startup limits and separators.
    pub fn reset(&mut self) {
        self.local = self.global.clone();
        self.registered.reset();
        self.display_errors = numeric::display_errors(&self.local[Key::DisplayErrors as usize]);
    }

    /// Borrows the C-string separator bytes until the next request mutation or reset.
    pub fn separators(&self) -> &[u8] {
        self.local[Key::Separators as usize].split(|byte| *byte == 0).next().unwrap()
    }

    /// Returns the validated whole-query input variable limit, including zero.
    pub fn max_variables(&self) -> i64 { self.max_variables }

    /// Returns the validated nesting limit read before each field registration.
    pub fn max_nesting(&self) -> i64 { self.max_nesting }

    /// Returns PHP's disabled, stdout, or stderr display mode without collapsing its raw INI value.
    pub fn display_errors(&self) -> u8 { self.display_errors }

    /// Lists the directives in name order with an identity owner for every string-valued cell:
    /// those of the lower-case `module`, or every one but mbstring's own.
    pub fn all(&self, details: bool, module: Option<&[u8]>) -> (ArrayGraph, Vec<(usize, usize, IniString)>) {
        let parsed = DIRECTIVES.iter().enumerate()
            .filter(|(_, directive)| module.is_none_or(|module| core_module(directive.name).to_ascii_lowercase().as_bytes() == module))
            .map(|(index, directive)| {
                // php registers these two without a default: an untouched one lists as null.
                let text = |value: &IniString| {
                    let unset = value.is_empty() && matches!(directive.name, "open_basedir" | "filter.default_flags");
                    (!unset).then(|| value.clone())
                };
                (directive.name, directive.access, text(&self.global[index]), text(&self.local[index]))
            });
        let registered = self.registered.rows(module).into_iter().map(|row| (row.name, row.access, row.global, row.local));
        let mut rows: Vec<_> = parsed.chain(registered).collect();
        rows.sort_by_key(|row| row.0);
        let mut arrays = vec![Vec::new()];
        let mut strings = Vec::new();
        for (index, (name, access, global, local)) in rows.into_iter().enumerate() {
            let mut raw = |value: Option<IniString>, array, entry| match value {
                Some(value) => { let text = Value::String(value.to_vec()); strings.push((array, entry, value)); text },
                None => Value::Null,
            };
            let value = if details {
                let child = arrays.len();
                arrays.push(vec![
                    (ArrayKey::String(b"global_value".to_vec()), raw(global, child, 0)),
                    (ArrayKey::String(b"local_value".to_vec()), raw(local, child, 1)),
                    (ArrayKey::String(b"access".to_vec()), Value::Int(access as i64)),
                ]);
                Value::Array(child)
            } else { raw(local, 0, index) };
            arrays[0].push((ArrayKey::String(name.as_bytes().to_vec()), value));
        }
        (ArrayGraph::new(0, arrays).expect("unique Core keys and complete detail children"), strings)
    }

    /// The encodings php derives from `internal_encoding`, `input_encoding` and `output_encoding`,
    /// each falling back to `default_charset`.
    pub(crate) fn encodings(&self) -> [Vec<u8>; 3] {
        let text = |name: &[u8]| self.registered.get(name).map(|value| value.split(|byte| *byte == 0).next().unwrap().to_vec())
            .filter(|value| !value.is_empty());
        let charset = text(b"default_charset").unwrap_or_else(|| b"UTF-8".to_vec());
        [b"internal_encoding".as_slice(), b"input_encoding", b"output_encoding"].map(|name| text(name).unwrap_or_else(|| charset.clone()))
    }
}

/// Parses a leading signed decimal integer the way C's `atoi` does, for php's `precision`.
fn atoi(text: &[u8]) -> i64 {
    let text: Vec<u8> = text.iter().copied().skip_while(|byte| byte.is_ascii_whitespace()).collect();
    let (negative, digits) = match text.first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, &text[..]),
    };
    let value = digits.iter().take_while(|byte| byte.is_ascii_digit())
        .fold(0i64, |value, digit| value.saturating_mul(10).saturating_add(i64::from(digit - b'0')));
    if negative { -value } else { value }
}
