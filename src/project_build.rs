//! Purpose:
//! Reads the `[build]` table of the project's `elephc.toml`: `with = ["eval", "curl", ...]`, the
//! manifest spelling of the `--with-<name>` flags, so a project states once which capabilities
//! its builds carry (the interpreter above all) instead of repeating the flags on every command.
//!
//! Called from:
//! - `crate::entry::run` on the compile path, right after the command line is parsed, as
//!   `[ini]` and `[monitoring]` are.
//!
//! Key details:
//! - The manifest is the one `[ini]` uses, found the same way: the nearest `elephc.toml` walking
//!   up from the entry file's directory.
//! - Every name is validated like the CLI validates `--with-<name>`; an unknown one is an error
//!   listing nothing silently dropped. `web`, `apm` and `monitoring` have tables or flags of
//!   their own and are refused here with a pointer to them.
//! - Adding a name only ever adds a capability: the command line cannot remove one.
//! - `[build] include` lists PHP files, directories or globs to compile as include units
//!   (`crate::build_include`).
//! - The `[web]` table carries `handler = "Class::method"`, the manifest spelling of
//!   `--web-handler`: the method an application worker (`--web-lifecycle=application`) replays
//!   per request. The command line wins; a build that is not an application worker ignores it.
//! - `[web] static = "public"` is the manifest spelling of `--web-static`: the directory,
//!   relative to the manifest, whose files a `--web` server answers itself. Its real absolute
//!   path is recorded in the binary. The command line wins; other builds ignore it.

use std::path::Path;

use serde::Deserialize;

/// `[build]`: what every build of the project carries.
#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct BuildTable {
    /// Capability names, as `--with-<name>` spells them.
    with: Option<Vec<String>>,
    /// Directory (relative to the manifest) every compile-time include must stay under.
    confine_includes: Option<String>,
    /// PHP files, directories or globs (relative to the manifest) compiled as include units.
    include: Option<Vec<String>>,
}

/// `[web]`: how a `--web` build serves requests.
#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct WebTable {
    /// `Class::method` replayed per request by an application worker.
    handler: Option<String>,
    /// Directory (relative to the manifest) whose files the server answers itself.
    #[serde(rename = "static")]
    static_dir: Option<String>,
}

/// Parses `[web] static` of one manifest's text: the public directory, resolved against
/// `manifest_dir` when relative.
pub(crate) fn parse_web_static(text: &str, manifest_dir: &Path) -> Result<Option<std::path::PathBuf>, String> {
    let document: toml::Table = toml::from_str(text).map_err(|error| format!("invalid TOML: {error}"))?;
    let Some(value) = document.get("web") else {
        return Ok(None);
    };
    let table: WebTable = value.clone().try_into().map_err(|error| format!("[web]: {error}"))?;
    match table.static_dir {
        None => Ok(None),
        Some(dir) if dir.is_empty() => Err("[web] static: the directory cannot be empty".to_string()),
        Some(dir) => Ok(Some(manifest_dir.join(dir))),
    }
}

/// Resolves the public directory to its absolute real path, which the binary records.
fn real_static_directory(dir: &Path) -> Result<std::path::PathBuf, String> {
    match std::fs::canonicalize(dir) {
        Ok(real) if real.is_dir() => Ok(real),
        _ => Err(format!("static directory `{}` is not a directory", dir.display())),
    }
}

/// Parses the `[web]` table of one manifest's text into its validated `handler`, if any.
pub(crate) fn parse_web_handler(text: &str) -> Result<Option<String>, String> {
    let document: toml::Table = toml::from_str(text).map_err(|error| format!("invalid TOML: {error}"))?;
    let Some(value) = document.get("web") else {
        return Ok(None);
    };
    let table: WebTable = value.clone().try_into().map_err(|error| format!("[web]: {error}"))?;
    table
        .handler
        .map(|handler| crate::cli::validate_web_handler(&handler).map_err(|message| format!("[web] handler: {message}")))
        .transpose()
}

/// Parses `[build] confine_includes` of one manifest's text: the directory, resolved against
/// `manifest_dir` when relative, that compile-time includes are confined to.
pub(crate) fn parse_confine_includes(text: &str, manifest_dir: &Path) -> Result<Option<std::path::PathBuf>, String> {
    let document: toml::Table = toml::from_str(text).map_err(|error| format!("invalid TOML: {error}"))?;
    let Some(value) = document.get("build") else {
        return Ok(None);
    };
    let table: BuildTable = value.clone().try_into().map_err(|error| format!("[build]: {error}"))?;
    match table.confine_includes {
        None => Ok(None),
        Some(root) if root.is_empty() => Err("[build] confine_includes: the root directory cannot be empty".to_string()),
        Some(root) => Ok(Some(manifest_dir.join(root))),
    }
}

/// Parses `[build] include` of one manifest's text: the entries as written.
pub(crate) fn parse_include(text: &str) -> Result<Vec<String>, String> {
    let document: toml::Table = toml::from_str(text).map_err(|error| format!("invalid TOML: {error}"))?;
    let Some(value) = document.get("build") else {
        return Ok(Vec::new());
    };
    let table: BuildTable = value.clone().try_into().map_err(|error| format!("[build]: {error}"))?;
    Ok(table.include.unwrap_or_default())
}

/// Parses the `[build]` table of one manifest's text into validated capability names.
pub(crate) fn parse(text: &str) -> Result<Vec<String>, String> {
    let document: toml::Table = toml::from_str(text).map_err(|error| format!("invalid TOML: {error}"))?;
    let Some(value) = document.get("build") else {
        return Ok(Vec::new());
    };
    let table: BuildTable = value.clone().try_into().map_err(|error| format!("[build]: {error}"))?;
    let mut names = Vec::new();
    for name in table.with.unwrap_or_default() {
        match name.as_str() {
            "web" => return Err("[build] with: `web` is a build mode, not a capability: pass `--web`".to_string()),
            "apm" | "monitoring" => {
                return Err(format!("[build] with: `{name}` is configured by the [{name}] table"));
            }
            _ if crate::cli::with_flag_is_known(&name) => {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            _ => {
                return Err(format!(
                    "[build] with: unknown capability `{name}`: expected one of: {}",
                    crate::cli::with_flag_names().join(", ")
                ));
            }
        }
    }
    Ok(names)
}

/// The capabilities the nearest `elephc.toml` above `source` asks for, or none without a
/// manifest. An unreadable or invalid manifest is an error, as for `[ini]`.
pub(crate) fn project_capabilities(source: &Path) -> Result<Vec<String>, String> {
    let Some((manifest, text)) = project_manifest(source)? else {
        return Ok(Vec::new());
    };
    parse(&text).map_err(|message| format!("{}: {message}", manifest.display()))
}

/// The manifest text of the nearest `elephc.toml` above `source`, with its path, if there is one.
fn project_manifest(source: &Path) -> Result<Option<(std::path::PathBuf, String)>, String> {
    let directory = source.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if std::fs::canonicalize(directory).is_err() {
        return Ok(None);
    }
    let Some(project) = crate::native_deps::discover_for_source(source).map_err(|error| error.to_string())? else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(&project.manifest)
        .map_err(|error| format!("cannot read {}: {error}", project.manifest.display()))?;
    Ok(Some((project.manifest, text)))
}

/// Adds the manifest's capabilities to the build: each joins `with_crates`, and `eval` links the
/// interpreter, exactly as `--with-eval` does.
pub(crate) fn apply_to_build(config: &mut crate::cli::CliConfig) -> Result<(), String> {
    for name in project_capabilities(Path::new(&config.filename))? {
        if name == "eval" {
            config.no_interpreter = false;
        }
        config.with_crates.insert(name);
    }
    if config.confine_includes.is_none() {
        if let Some((manifest, text)) = project_manifest(Path::new(&config.filename))? {
            let directory = manifest.parent().unwrap_or(Path::new("."));
            config.confine_includes =
                parse_confine_includes(&text, directory).map_err(|message| format!("{}: {message}", manifest.display()))?;
        }
    }
    if let Some((manifest, text)) = project_manifest(Path::new(&config.filename))? {
        let directory = manifest.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let describe = |message: String| format!("{}: {message}", manifest.display());
        let entries = parse_include(&text).map_err(describe)?;
        config.build_include = crate::build_include::resolve_entries(&entries, directory).map_err(describe)?;
    }
    if config.web && config.web_application && config.web_handler.is_none() {
        if let Some((manifest, text)) = project_manifest(Path::new(&config.filename))? {
            config.web_handler = parse_web_handler(&text).map_err(|message| format!("{}: {message}", manifest.display()))?;
        }
    }
    if config.web {
        if config.web_static.is_none() {
            if let Some((manifest, text)) = project_manifest(Path::new(&config.filename))? {
                let directory = manifest.parent().unwrap_or(Path::new("."));
                config.web_static =
                    parse_web_static(&text, directory).map_err(|message| format!("{}: {message}", manifest.display()))?;
            }
        }
        if let Some(dir) = config.web_static.take() {
            config.web_static = Some(real_static_directory(&dir)?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{parse, parse_confine_includes, parse_include, parse_web_handler, parse_web_static};

    /// `[build] confine_includes` resolves against the manifest directory and rejects an empty value.
    #[test]
    fn confine_includes_is_read_from_the_build_table() {
        let dir = std::path::Path::new("/p");
        assert_eq!(parse_confine_includes("[build]\nconfine_includes = \"src\"\n", dir).unwrap(), Some("/p/src".into()));
        assert_eq!(parse_confine_includes("[build]\nconfine_includes = \".\"\n", dir).unwrap(), Some("/p/.".into()));
        assert_eq!(parse_confine_includes("[ini]\nx = 1\n", dir).unwrap(), None);
        assert!(parse_confine_includes("[build]\nconfine_includes = \"\"\n", dir).is_err());
        assert!(parse("[build]\nconfine_includes = \"src\"\n").unwrap().is_empty());
    }

    /// `[build] include` keeps its entries as written and is empty when absent.
    #[test]
    fn include_entries_are_read_from_the_build_table() {
        assert_eq!(parse_include("[build]\ninclude = [\"var/a\", \"var/b\"]\n").unwrap(), ["var/a", "var/b"]);
        assert!(parse_include("[build]\nwith = []\n").unwrap().is_empty());
        assert!(parse_include("[build]\ninclude = \"var/a\"\n").is_err());
    }

    /// `[web] handler` validates like `--web-handler` and is optional.
    #[test]
    fn web_handler_is_validated_like_the_cli_flag() {
        assert_eq!(parse_web_handler("[web]\nhandler = \"\\\\App\\\\Runner::run\"\n").unwrap().as_deref(), Some("App\\Runner::run"));
        assert_eq!(parse_web_handler("[build]\nwith = []\n").unwrap(), None);
        assert!(parse_web_handler("[web]\nhandler = \"NoMethod\"\n").unwrap_err().contains("Class::method"));
        assert!(parse_web_handler("[web]\nhandlr = \"A::b\"\n").is_err());
    }

    /// `with` names validate like the CLI flags and keep their order without duplicates.
    #[test]
    fn with_names_are_validated_like_the_cli_flags() {
        assert_eq!(parse("[build]\nwith = [\"eval\", \"curl\", \"eval\"]\n").unwrap(), ["eval", "curl"]);
        assert!(parse("[ini]\nx = 1\n").unwrap().is_empty());
        assert!(parse("[build]\nwith = [\"nonesuch\"]\n").unwrap_err().contains("unknown capability"));
        assert!(parse("[build]\nwith = [\"web\"]\n").unwrap_err().contains("--web"));
        assert!(parse("[build]\nwith = [\"apm\"]\n").unwrap_err().contains("[apm]"));
        assert!(parse("[build]\nwidth = []\n").is_err());
    }

    /// `[web] static` resolves against the manifest directory, beside `handler`.
    #[test]
    fn web_static_is_read_from_the_web_table() {
        let dir = std::path::Path::new("/p");
        let both = "[web]\nhandler = \"A::b\"\nstatic = \"public\"\n";
        assert_eq!(parse_web_static(both, dir).unwrap(), Some("/p/public".into()));
        assert_eq!(parse_web_handler(both).unwrap().as_deref(), Some("A::b"));
        assert_eq!(parse_web_static("[web]\nhandler = \"A::b\"\n", dir).unwrap(), None);
        assert!(parse_web_static("[web]\nstatic = \"\"\n", dir).is_err());
        assert!(parse_web_static("[web]\nstatic = 1\n", dir).is_err());
    }
}
