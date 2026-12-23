//! Purpose:
//! Holds what the build compiles ahead of the autoload walk: the `opcache.preload` graph and,
//! without the interpreter, the project's data files.
//!
//! Called from:
//! - `crate::pipeline::compile()`, for the prelude probe first and the real walk after it.
//!
//! Key details:
//! - Both walks must start from the same declarations. A class only a data file names
//!   (FrameworkBundle's `secrets.php` names `SodiumVault`) was otherwise walked for real and
//!   never probed, so the prelude its methods need was never injected.
//! - Computed once: the probe asks first, and a probe without an autoload closure never does.

use std::path::{Path, PathBuf};

use crate::errors::CompileError;
use crate::fast_hash::{FastMap, FastSet};
use crate::parser::ast::Program;

/// The declarations and include units compiled ahead of the autoload walk.
#[derive(Default)]
pub(super) struct AheadOfWalk {
    preload: Program,
    data_functions: Program,
    pub(super) compiled_whole: Vec<PathBuf>,
    pub(super) include_units: Vec<crate::ir::IncludeUnit>,
    pub(super) class_files: FastMap<String, String>,
}

impl AheadOfWalk {
    /// Compiles the preload graph and the project's data files.
    pub(super) fn compile(
        ini_overrides: &[(String, String)],
        preload_cache_enabled: bool,
        base_dir: &Path,
        defines: &FastSet<String>,
        autoload: &crate::autoload::Registry,
    ) -> Result<Self, CompileError> {
        let mut ahead = Self::default();
        if let Some(preloaded) = super::preloaded_declarations(
            ini_overrides,
            preload_cache_enabled,
            base_dir,
            defines,
            autoload,
        )? {
            ahead.preload = preloaded.declarations;
            ahead.compiled_whole = preloaded.compiled_whole;
            ahead.include_units = preloaded.include_units;
            ahead.class_files = preloaded.class_files;
        }
        // A no-interpreter binary has no interpreter to run a file it did not compile, and an
        // include path computed at run time can name any of the project's data files
        // (`opcache_preload_sources::project_data_units`). They go in BEFORE the autoload pass,
        // so the classes their bodies name (a bundle's `Resources/config/*.php` names every
        // service class as `X::class`) are walked like any other reference.
        if crate::no_interpreter::is_enabled() {
            if let Some(root) = crate::autoload::project_root(base_dir) {
                let (functions, units) = crate::opcache_preload_sources::project_data_units(
                    &root,
                    defines,
                    &ahead.include_units,
                )?;
                ahead.data_functions = functions;
                ahead.include_units.extend(units);
            }
        }
        Ok(ahead)
    }

    /// Returns the name-resolved entry program with these declarations ahead of it. A name the
    /// entry declares for itself is dropped from the preload half: both reach
    /// `vendor/autoload.php`, and php declares each class once.
    pub(super) fn ahead_of(&self, entry: Program) -> Program {
        let declared = crate::opcache_preload_sources::declared_names(&entry);
        let mut program = self.data_functions.clone();
        program.extend(crate::opcache_preload_sources::without_redeclarations(
            self.preload.clone(),
            &declared,
        ));
        program.extend(entry);
        program
    }
}
