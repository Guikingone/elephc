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

use std::path::Path;

pub use catalog::{packages, version, ArchiveFormat, PackageSpec, PackageVersion, SourceArchive};
pub use cli::{native_help, parse_native_args, NativeCommand, NativeOptions, NativeParseOutcome};
pub use error::{NativeError, NativeErrorKind};
pub use orchestration::NativeRunOutput;
pub use project::{discover_for_source, ProjectPaths};

/// Returns the packages the project of `source` declares. A missing or unreadable manifest
/// declares none here; the resolver reports it when a build needs a package.
pub fn declared_packages(source: &std::path::Path) -> Vec<String> {
    discover_for_source(source)
        .ok()
        .flatten()
        .and_then(|project| manifest::ManifestDocument::load(&project.manifest).ok())
        .map(|manifest| manifest.dependencies().keys().cloned().collect())
        .unwrap_or_default()
}
pub use requirements::NativeRequirement;
pub use resolver::{
    check_project_lock, resolve_for_compilation, resolve_for_compilation_in_cache,
    ResolvedNativePackage,
};
pub use toolchain::NativeToolchain;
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
