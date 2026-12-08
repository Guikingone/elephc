//! Purpose:
//! Exposes curated native dependency commands, immutable catalog types, and read-only compilation resolution.
//!
//! Called from:
//! - Top-level CLI dispatch, compiler pipeline integration, tests, and future curated package recipes.
//!
//! Key details:
//! - Native commands own materialization; compilation resolution is read-only and never falls back to system libraries.

pub(crate) mod archive;
pub(crate) mod cache;
mod catalog;
mod cli;
mod doctor;
mod download;
mod error;
mod lockfile;
mod manifest;
mod materialize;
mod orchestration;
mod prune;
pub(crate) mod project;
mod receipt;
mod recipe;
mod recipes;
mod requirements;
mod resolver;
pub(crate) mod toolchain;
mod util;
pub(crate) use util::atomic_write;

use std::collections::HashSet;
use std::path::Path;

use crate::codegen::platform::Target;

pub use catalog::{packages, version, ArchiveFormat, PackageSpec, PackageVersion, SourceArchive};
pub use cli::{native_help, parse_native_args, NativeCommand, NativeOptions, NativeParseOutcome};
pub use error::{NativeError, NativeErrorKind};
pub use orchestration::NativeRunOutput;
pub use project::{discover_for_source, ProjectPaths};
pub use requirements::NativeRequirement;
pub use resolver::{resolve_for_compilation, resolve_for_compilation_in_cache, ResolvedNativePackage};
pub use toolchain::NativeToolchain;

/// Native packages a project manifest already declares, plus whether its lock still
/// matches that manifest. A scan uses this to avoid demanding a package forever.
#[derive(Debug, Default)]
pub(crate) struct DeclaredPackages {
    pub(crate) packages: HashSet<String>,
    /// Declared packages whose target artifact receipt and link inputs are present and valid.
    pub(crate) ready: HashSet<String>,
    pub(crate) lock_fresh: bool,
}

/// Reads the manifest/lock nearest `source`. Returns `None` when there is no project,
/// and an error when a present manifest cannot be parsed: silently disabling the
/// declared-package filter would make the scan demand a package the build already has.
/// A declared package is ready only when the selected target's receipt and link inputs
/// verify, so a fresh checkout with an empty cache stays a finding.
pub(crate) fn declared_packages(
    source: &Path,
    target: Target,
) -> Result<Option<DeclaredPackages>, String> {
    let Some(project) = project::discover_for_source(source).ok().flatten() else {
        return Ok(None);
    };
    if !project.manifest.exists() {
        return Ok(None);
    }
    let manifest = manifest::ManifestDocument::load(&project.manifest).map_err(|error| {
        format!(
            "cannot parse native manifest '{}': {error}",
            project.manifest.display()
        )
    })?;
    let packages: HashSet<String> = manifest.dependencies().keys().cloned().collect();
    let lock_fresh = lockfile::NativeLock::load(&project.lock)
        .ok()
        .map(|lock| lock.validate_current(&manifest).is_ok())
        .unwrap_or(false);
    let mut ready = HashSet::new();
    for package in &packages {
        let requirements = [NativeRequirement::package(package.clone())];
        if resolve_for_compilation(source, target, &requirements).is_ok() {
            ready.insert(package.clone());
        }
    }
    Ok(Some(DeclaredPackages {
        packages,
        ready,
        lock_fresh,
    }))
}

/// Shared with `php_ext`, which compiles hosted extensions with the same target
/// toolchain. Re-exported rather than reimplemented so both paths keep the same
/// environment hygiene and exit-code checking.
pub(crate) use toolchain::run_checked;

/// Executes a native command with the production HTTPS, curated recipe, and system toolchain services.
pub fn run_native_command(command: &NativeCommand, cwd: &Path) -> Result<NativeRunOutput, NativeError> {
    let downloader = download::HttpsDownloader::new()?;
    orchestration::run_native_command_with(
        command,
        cwd,
        &downloader,
        &recipe::CuratedRecipes,
        &toolchain::SystemToolchains,
    )
}

#[cfg(test)]
mod tests {
    use super::declared_packages;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// A malformed project manifest must surface an error instead of silently turning
    /// off the scanner's declared-package filter.
    #[test]
    fn declared_packages_reports_a_malformed_manifest() {
        let root = std::env::temp_dir().join(format!(
            "elephc-native-declared-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("elephc.toml"),
            "[native]\nschema = 1\ndependencies = { curl = \"8.11.1\" }\n",
        )
        .unwrap();
        assert!(declared_packages(
            &root.join("main.php"),
            crate::codegen::platform::Target::detect_host()
        )
        .is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
