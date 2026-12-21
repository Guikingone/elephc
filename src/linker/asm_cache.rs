//! Purpose:
//! Caches assembled slice objects by the CONTENT of the slice, so a rebuild that
//! changed nothing in a slice never runs the assembler over that slice again.
//!
//! Called from:
//! - `crate::linker::assemble_parallel()`, once per contiguous slice produced by
//!   `crate::linker::asm_split`.
//!
//! Key details:
//! - The key is the SHA-256 of the RENDERED slice text, not of a byte range of the
//!   input. A rendered slice already carries its section replay, its promoted
//!   renames and its own visibility footer, so it is self-contained: two runs that
//!   render the same string must assemble to the same object.
//! - The assembler is part of the key. `/usr/bin/as` on macOS is a shim that execs
//!   clang, so the bytes it produces track the installed Command Line Tools; the
//!   tool's path, its arguments, its length and its modification time all go in.
//! - This is a DIFFERENT cache from the runtime object's and lives in its own
//!   directory, so `runtime_cache::storage`'s canonical-name matcher can never
//!   match a slice object and the runtime cache's bound of eight entries can never
//!   evict one.
//! - Publication is atomic (unique temporary, then rename) and a SHA-256 integrity
//!   sidecar is verified before any reuse, the same shape as `runtime_cache`.
//! - The directory is per-user and vetted (`crate::private_cache`): no shared temporary-directory
//!   fallback, `0700`, owned by the current user, temporaries created `O_EXCL | O_NOFOLLOW`.
//! - Every failure here is silent and falls back to assembling. A cache that
//!   cannot be read or written must make the next build slower, never wrong.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

/// Bumped whenever the splitter's rendering or this module's naming changes.
///
/// The slice text is hashed, so a rendering change is already visible in the key.
/// A change to the NAME format, or to what the assembler is invoked with, is not,
/// and this is what retires those entries.
const ASM_CACHE_FORMAT_VERSION: u32 = 2;

/// Maximum published slice objects retained before the oldest are pruned.
///
/// Sized for several builds' worth of slices rather than the runtime cache's eight
/// entries: one Symfony build at the default job count publishes on the order of
/// ten, and a developer moving between branches wants the other branch's slices to
/// still be there when they come back.
const MAX_ASM_CACHE_OBJECTS: usize = 256;

/// The cache key of one slice: a SHA-256 digest, chained as the slice's chunks are rendered.
pub(super) type SliceKey = [u8; 32];

/// Returns whether the slice cache may be consulted and published to.
///
/// `ELEPHC_ASM_CACHE=0` (or `off`) takes the plain assemble-every-slice path, which
/// is what the identity gate compares against. Only those two values disable it, so
/// a typo cannot silently turn the cache off and hide a stale-object bug.
pub(super) fn is_enabled() -> bool {
    enabled_from_env(std::env::var("ELEPHC_ASM_CACHE").ok().as_deref())
}

/// Maps an `ELEPHC_ASM_CACHE` value to whether the slice cache is consulted.
///
/// Unset keeps the cache on. Only `0` and `off` disable it: anything else stays on,
/// so a typo cannot silently retire the cache and hide the fact that a build is
/// paying full assembler time.
fn enabled_from_env(value: Option<&str>) -> bool {
    !matches!(value, Some("0") | Some("off"))
}

/// Cache directory for slice objects, beside the runtime cache but never inside it.
///
/// `None` when no per-user cache root exists: the cache is then off instead of living in a
/// shared temporary directory another user could pre-create.
fn asm_cache_dir() -> Option<PathBuf> {
    crate::private_cache::user_cache_root().map(|root| root.join("asm"))
}

/// SHA-256 of `bytes`, as lowercase hex.
fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Lowercase hex of a byte string.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Identity of the assembler this build will invoke.
///
/// Two different assemblers can turn one slice into two different objects, so the
/// tool has to be part of the key. The program name and its arguments cover the
/// target selection; the binary's length and modification time cover a toolchain
/// upgrade that keeps the same path, which on macOS is how a Command Line Tools
/// update arrives.
pub(super) fn assembler_identity(command: &Command) -> String {
    let mut identity = format!(
        "v{ASM_CACHE_FORMAT_VERSION}:{}",
        command.get_program().to_string_lossy()
    );
    for argument in command.get_args() {
        identity.push(':');
        identity.push_str(&argument.to_string_lossy());
    }
    identity.push_str(&tool_stamp(command.get_program()));
    identity
}

/// Identity of the assembler a build runs when the in-tree one (`inhouse`) may produce its objects.
///
/// That assembler is part of the elephc executable, so the executable's length and modification
/// time join the system assembler's identity (kept because a slice it cannot handle still goes to
/// `as`): a rebuilt compiler, say after an encoder fix, no longer reuses objects the previous one
/// wrote. The tag also keeps these keys apart from objects `as` built from the same text.
pub(super) fn inhouse_assembler_identity(command: &Command) -> String {
    let mut identity = assembler_identity(command);
    identity.push_str(":inhouse");
    if let Ok(executable) = std::env::current_exe() {
        identity.push_str(&tool_stamp(executable.as_os_str()));
    }
    identity
}

/// Returns the length and modification time of the assembler binary, when readable.
///
/// A tool found on `PATH` rather than by absolute path has no metadata to read here;
/// the name and arguments still identify it, and a toolchain swap that also renames
/// the tool is covered. An unreadable tool contributes nothing rather than failing.
fn tool_stamp(program: &OsStr) -> String {
    let Ok(metadata) = fs::metadata(program) else {
        return String::new();
    };
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    format!(":{}:{}", metadata.len(), modified)
}

/// Returns the cache key for one rendered slice under one assembler.
#[cfg(test)]
pub(super) fn slice_key(slice: &str, identity: &str) -> SliceKey {
    extend_slice_key(slice_key_seed(identity), slice.as_bytes())
}

/// The key of an empty slice under one assembler: what `extend_slice_key` starts from.
pub(super) fn slice_key_seed(identity: &str) -> SliceKey {
    extend_slice_key([0; 32], identity.as_bytes())
}

/// The keys of the slices the in-tree assembler cut out of one whole listing, one per slice.
///
/// The cuts follow `parts` (the number of targets searched), not `count` (the cuts found: a
/// target with no legal cut is dropped), so two job counts that yield the same slice count still
/// cut at different offsets and must not share entries.
pub(super) fn listing_slice_keys(identity: &str, source: &str, count: usize, parts: usize) -> Vec<SliceKey> {
    let seed = extend_slice_key(slice_key_seed(identity), b"inhouse-listing\n");
    let whole = extend_slice_key(seed, source.as_bytes());
    (0..count)
        .map(|index| extend_slice_key(whole, format!("{index}/{count}/{parts}").as_bytes()))
        .collect()
}

/// Extends a slice key with the slice's next bytes: `SHA-256(key || length || bytes)`.
///
/// The length frames each chunk, so two different chunkings of the same bytes cannot be
/// confused with one another and a slice is keyed chunk by chunk as it is written, never held
/// whole in memory. The chunking is deterministic for one rendered slice.
pub(super) fn extend_slice_key(key: SliceKey, bytes: &[u8]) -> SliceKey {
    let mut hasher = Sha256::new();
    hasher.update(key);
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
    hasher.finalize().into()
}

/// The bytes that fold a promotion decision into a directly assembled slice's key.
///
/// The in-tree assembler renames every promoted temporary while it assembles, so an object
/// depends on the promoted-symbol map as well as on its own text: a slice whose bytes did not
/// change, but which now names a temporary some other slice newly published, assembles to a
/// different object. Sorted so the same decision always yields the same bytes.
pub(super) fn promotion_key_bytes<'a>(promoted: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<u8> {
    let mut pairs: Vec<(&str, &str)> = promoted.collect();
    pairs.sort_unstable();
    let mut bytes = b"promoted\n".to_vec();
    for (name, renamed) in pairs {
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(b'=');
        bytes.extend_from_slice(renamed.as_bytes());
        bytes.push(b'\n');
    }
    bytes
}

/// Canonical file name for a cached slice object.
///
/// The shape deliberately shares no prefix with the runtime cache's
/// `runtime-v<version>-...-heap<n>.o`, so that even if the two ever landed in one
/// directory neither module's name matcher could claim the other's entries.
fn cache_name(key: SliceKey) -> String {
    format!("asmslice-v{}-a{}.o", env!("CARGO_PKG_VERSION"), hex(&key))
}

/// Returns whether a cached object still matches its integrity sidecar.
fn is_intact(object: &Path, integrity: &Path) -> bool {
    let Ok(bytes) = fs::read(object) else {
        return false;
    };
    let Ok(expected) = fs::read_to_string(integrity) else {
        return false;
    };
    expected.trim() == sha256_hex(&bytes)
}

/// Materializes a cached slice object at `destination`, if one is published and intact.
///
/// A hardlink is preferred: it costs no bytes and survives the cache pruning the
/// entry, because the inode outlives the canonical name. A copy is the fallback for
/// a cache on another filesystem. The destination is removed first so a hardlink
/// cannot fail merely because the previous build left a file there, and so a miss never leaves a
/// stale hard link behind for the assembler to write through.
pub(super) fn reuse(key: SliceKey, destination: &Path) -> bool {
    match asm_cache_dir() {
        Some(directory) if crate::private_cache::is_private_dir(&directory) => {
            reuse_in(&directory, key, destination)
        }
        // The destination is still unlinked: see `reuse_in`.
        _ => {
            let _ = fs::remove_file(destination);
            false
        }
    }
}

/// `reuse`, against an explicit directory, so the storage can be tested without
/// mutating the process environment under a threaded test harness.
fn reuse_in(directory: &Path, key: SliceKey, destination: &Path) -> bool {
    let name = cache_name(key);
    let object = directory.join(&name);
    let integrity = directory.join(format!("{name}.integrity"));
    // Unlink first on a miss too: a previous build can have left the name as a HARD LINK to a
    // cache entry, and the assembler would then write through it into that entry.
    let _ = fs::remove_file(destination);
    if !is_intact(&object, &integrity) {
        return false;
    }
    if fs::hard_link(&object, destination).is_ok() {
        return true;
    }
    fs::copy(&object, destination).is_ok()
}

/// Publishes one freshly assembled slice object under its content key.
///
/// Best effort throughout. The object is written to a process-unique temporary and
/// renamed, so a reader can never observe a partial object under the canonical name;
/// the sidecar is written the same way and only after the object is in place, so an
/// entry is never advertised as intact before it is.
pub(super) fn publish(key: SliceKey, object: &Path) {
    if let Some(directory) = asm_cache_dir() {
        if crate::private_cache::ensure_private_dir(&directory) {
            publish_in(&directory, key, object);
        }
    }
}

/// `publish`, against an explicit directory, so the storage can be tested without
/// mutating the process environment under a threaded test harness.
fn publish_in(directory: &Path, key: SliceKey, object: &Path) {
    let name = cache_name(key);
    let canonical = directory.join(&name);
    // An entry that no longer matches its sidecar is replaced, not kept: refusing it forever
    // would make the slice reassemble on every build.
    if canonical.exists() && is_intact(&canonical, &directory.join(format!("{name}.integrity"))) {
        return;
    }
    let Ok(bytes) = fs::read(object) else {
        return;
    };
    let unique = format!("{}_{}", std::process::id(), &hex(&key)[..16]);
    let temporary = directory.join(format!("{name}.{unique}.tmp"));
    if crate::private_cache::write_new(&temporary, &bytes).is_err() {
        let _ = fs::remove_file(&temporary);
        return;
    }
    if fs::rename(&temporary, &canonical).is_err() {
        let _ = fs::remove_file(&temporary);
        return;
    }
    let integrity_temporary = directory.join(format!("{name}.integrity.{unique}.tmp"));
    let digest = format!("{}\n", sha256_hex(&bytes));
    if crate::private_cache::write_new(&integrity_temporary, digest.as_bytes()).is_err() {
        let _ = fs::remove_file(&integrity_temporary);
        return;
    }
    if fs::rename(&integrity_temporary, directory.join(format!("{name}.integrity"))).is_err() {
        let _ = fs::remove_file(&integrity_temporary);
    }
}

/// Removes the oldest published slice objects beyond the cache bound.
///
/// Housekeeping is best effort so an unreadable stale entry cannot fail a build.
/// Only this module's canonical names are considered, so an unrelated file sharing
/// the directory is never removed, and the entries this build just used are kept
/// whatever their age.
pub(super) fn prune(keep: &[SliceKey]) {
    if let Some(directory) = asm_cache_dir() {
        if crate::private_cache::is_private_dir(&directory) {
            prune_in(&directory, keep);
        }
    }
}

/// `prune`, against an explicit directory, so it can be tested directly.
fn prune_in(directory: &Path, keep: &[SliceKey]) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let kept: Vec<String> = keep.iter().map(|&key| cache_name(key)).collect();
    let mut objects: Vec<(PathBuf, SystemTime, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?.to_string();
            if !name_is_canonical(&name) {
                return None;
            }
            let metadata = entry.metadata().ok()?;
            if !metadata.is_file() {
                return None;
            }
            Some((path, metadata.modified().unwrap_or(UNIX_EPOCH), name))
        })
        .collect();
    if objects.len() <= MAX_ASM_CACHE_OBJECTS {
        return;
    }
    objects.sort_by_key(|(_, modified, _)| *modified);
    let excess = objects.len() - MAX_ASM_CACHE_OBJECTS;
    for (path, _, name) in objects
        .into_iter()
        .filter(|(_, _, name)| !kept.contains(name))
        .take(excess)
    {
        if fs::remove_file(&path).is_err() {
            continue;
        }
        let _ = fs::remove_file(directory.join(format!("{name}.integrity")));
    }
}

/// Returns whether a file name is a published slice object rather than a temporary.
///
/// A temporary always carries a `.tmp` suffix, and the integrity sidecar carries
/// `.integrity`, so neither can be mistaken for an object to prune on its own.
fn name_is_canonical(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("asmslice-v") else {
        return false;
    };
    let Some(without_extension) = rest.strip_suffix(".o") else {
        return false;
    };
    let Some((version, key)) = without_extension.rsplit_once("-a") else {
        return false;
    };
    !version.is_empty()
        && key.len() == 64
        && key.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    //! Unit tests for the slice object cache.

    use super::*;

    /// A different promotion decision keys differently; the order the map yields does not matter.
    #[test]
    fn the_promotion_key_follows_the_decision_not_the_map_order() {
        let one = promotion_key_bytes([("La", "_x_La"), ("Lb", "_x_Lb")].into_iter());
        let reordered = promotion_key_bytes([("Lb", "_x_Lb"), ("La", "_x_La")].into_iter());
        let wider = promotion_key_bytes([("La", "_x_La"), ("Lb", "_x_Lb"), ("Lc", "_x_Lc")].into_iter());
        assert_eq!(one, reordered);
        assert_ne!(extend_slice_key([1; 32], &one), extend_slice_key([1; 32], &wider));
    }

    /// The in-tree assembler lives in the elephc executable, so its identity must differ from the
    /// system assembler's and carry the executable's stamp.
    #[test]
    fn the_in_tree_assembler_identity_names_the_executable() {
        let command = Command::new("as");
        let system = assembler_identity(&command);
        let inhouse = inhouse_assembler_identity(&command);
        assert!(inhouse.starts_with(&system));
        assert!(inhouse.contains(":inhouse:"), "no executable stamp in {inhouse}");
        assert_ne!(
            slice_key("        ret\n", &system),
            slice_key("        ret\n", &inhouse)
        );
    }

    /// Two target counts that end up with the same number of slices cut at different offsets, so
    /// their slices must not share keys.
    #[test]
    fn self_cut_keys_depend_on_the_number_of_cut_targets() {
        let listing = "        ret\n";
        assert_ne!(
            listing_slice_keys("v1:as", listing, 3, 16),
            listing_slice_keys("v1:as", listing, 3, 8)
        );
        assert_eq!(
            listing_slice_keys("v1:as", listing, 3, 16),
            listing_slice_keys("v1:as", listing, 3, 16)
        );
    }

    /// A key must depend on the slice text.
    #[test]
    fn a_different_slice_takes_a_different_key() {
        let identity = "v1:as:-arch:arm64";
        assert_ne!(
            slice_key("        ret\n", identity),
            slice_key("        nop\n", identity)
        );
    }

    /// A key is a 256-bit SHA-256 chain, so its published name carries 64 hex digits and no two
    /// keys of the 64-bit FNV era can alias it.
    #[test]
    fn a_key_is_a_sha256_digest() {
        let key = slice_key("        ret\n", "v1:as:-arch:arm64");
        assert_eq!(key.len(), 32);
        let name = cache_name(key);
        let digits = name.rsplit_once("-a").unwrap().1.trim_end_matches(".o");
        assert_eq!(digits.len(), 64);
        // Chunk framing: moving a byte across a chunk boundary changes the key.
        let seed = slice_key_seed("id");
        assert_ne!(
            extend_slice_key(extend_slice_key(seed, b"ab"), b"c"),
            extend_slice_key(extend_slice_key(seed, b"a"), b"bc")
        );
    }

    /// The integrity sidecar is the SHA-256 of the object, not a 64-bit FNV.
    #[test]
    fn the_integrity_sidecar_is_a_sha256_of_the_object() {
        let directory = scratch("sidecar");
        let source = directory.join("slice0.o");
        fs::write(&source, b"OBJECTBYTES").expect("write source object");
        let key = slice_key("        ret\n", "v1:as:-arch:arm64");
        publish_in(&directory, key, &source);
        let sidecar = fs::read_to_string(directory.join(format!("{}.integrity", cache_name(key)))).unwrap();
        assert_eq!(sidecar.trim(), sha256_hex(b"OBJECTBYTES"));
        assert_eq!(sidecar.trim().len(), 64);
        let _ = fs::remove_dir_all(&directory);
    }

    /// A key must depend on the assembler, not only on the text.
    #[test]
    fn the_same_slice_under_a_different_assembler_takes_a_different_key() {
        let slice = "        ret\n";
        assert_ne!(
            slice_key(slice, "v1:as:-arch:arm64"),
            slice_key(slice, "v1:as:-arch:x86_64")
        );
    }

    /// The same text under the same assembler must key the same, or nothing hits.
    #[test]
    fn the_same_slice_under_the_same_assembler_takes_the_same_key() {
        let identity = "v1:as:-arch:arm64";
        assert_eq!(slice_key("        ret\n", identity), slice_key("        ret\n", identity));
    }

    /// The published name must be recognisable, and nothing else may be.
    #[test]
    fn only_a_published_object_name_is_canonical() {
        let name = cache_name([0x01; 32]);
        assert!(name_is_canonical(&name), "{name} should be canonical");
        assert!(!name_is_canonical(&format!("{name}.integrity")));
        assert!(!name_is_canonical(&format!("{name}.4242_0123456789abcdef.tmp")));
        assert!(!name_is_canonical(&format!("asmslice-v0.1.0-a{}.o", "Z".repeat(64))));
        assert!(!name_is_canonical("asmslice-v0.1.0-a0123.o"));
        // the 64-bit names of the previous FNV format are never matched, hence never reused
        assert!(!name_is_canonical("asmslice-v0.1.0-a0123456789abcdef.o"));
    }

    /// A slice object must never be mistaken for a runtime cache object.
    ///
    /// The two caches live in different directories, but the runtime cache's pruner
    /// matches by NAME, so a shape that could satisfy both would be a latent way for
    /// one cache to evict the other's entries.
    #[test]
    fn a_slice_object_name_is_not_a_runtime_cache_object_name() {
        let name = cache_name([0xfe; 32]);
        assert!(!name.starts_with("runtime-v"));
        assert!(!name.contains("-heap"));
        assert!(!name.contains("-rt"));
    }

    /// The cache is on unless explicitly disabled, and a typo keeps it on.
    ///
    /// `no` and the empty string are in here deliberately: a value that looks like a
    /// refusal but is not one of the two accepted spellings must leave the cache ON,
    /// so nobody believes they disabled it while the build still consults it.
    #[test]
    fn only_zero_and_off_disable_the_cache() {
        assert!(enabled_from_env(None));
        assert!(!enabled_from_env(Some("0")));
        assert!(!enabled_from_env(Some("off")));
        assert!(enabled_from_env(Some("1")));
        assert!(enabled_from_env(Some("")));
        assert!(enabled_from_env(Some("no")));
        assert!(enabled_from_env(Some("false")));
    }

    /// Creates a directory this test owns, named so no other test can collide.
    fn scratch(tag: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "elephc_asm_cache_{}_{}",
            std::process::id(),
            tag
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).expect("create scratch directory");
        directory
    }

    /// A published entry must come back byte for byte.
    #[test]
    fn a_published_object_is_reused() {
        let directory = scratch("reuse");
        let source = directory.join("slice0.o");
        fs::write(&source, b"OBJECTBYTES").expect("write source object");
        let key = slice_key("        ret\n", "v1:as:-arch:arm64");
        publish_in(&directory, key, &source);

        let destination = directory.join("restored.o");
        assert!(reuse_in(&directory, key, &destination), "an intact entry must be reused");
        assert_eq!(fs::read(&destination).expect("read restored"), b"OBJECTBYTES");
        let _ = fs::remove_dir_all(&directory);
    }

    /// A published object whose bytes no longer match its sidecar must be refused.
    ///
    /// This is the check that stops a truncated or corrupted object being linked as
    /// if it were the assembler's own output.
    #[test]
    fn a_tampered_object_is_refused() {
        let directory = scratch("tampered");
        let source = directory.join("slice0.o");
        fs::write(&source, b"OBJECTBYTES").expect("write source object");
        let key = slice_key("        ret\n", "v1:as:-arch:arm64");
        publish_in(&directory, key, &source);

        fs::write(directory.join(cache_name(key)), b"CORRUPTED!!").expect("tamper");
        let destination = directory.join("restored.o");
        assert!(
            !reuse_in(&directory, key, &destination),
            "a tampered entry must be refused"
        );
        let _ = fs::remove_dir_all(&directory);
    }

    /// An object with no sidecar at all must be refused rather than trusted.
    #[test]
    fn an_object_without_its_sidecar_is_refused() {
        let directory = scratch("nosidecar");
        let key = slice_key("        ret\n", "v1:as:-arch:arm64");
        fs::write(directory.join(cache_name(key)), b"OBJECTBYTES").expect("write object");
        let destination = directory.join("restored.o");
        assert!(!reuse_in(&directory, key, &destination));
        let _ = fs::remove_dir_all(&directory);
    }

    /// A miss must report a miss rather than leaving a stale destination in place.
    #[test]
    fn a_miss_does_not_leave_the_previous_destination_behind() {
        let directory = scratch("miss");
        let destination = directory.join("restored.o");
        fs::write(&destination, b"STALEOBJECT").expect("write stale");
        let key = slice_key("        nop\n", "v1:as:-arch:arm64");
        assert!(!reuse_in(&directory, key, &destination), "nothing was published");
        assert!(!destination.exists(), "a miss must unlink the stale destination");
        let _ = fs::remove_dir_all(&directory);
    }

    /// A destination left as a hard link to an entry by an earlier build must not let the next
    /// build's assembler write through it into that entry.
    #[test]
    fn a_miss_after_a_hit_does_not_write_through_the_cache_entry() {
        let directory = scratch("hardlink");
        let source = directory.join("slice0.o");
        fs::write(&source, b"OBJECTBYTES").expect("write source object");
        let hit = slice_key("        ret\n", "v1:as:-arch:arm64");
        publish_in(&directory, hit, &source);
        let destination = directory.join("restored.o");
        assert!(reuse_in(&directory, hit, &destination));

        let miss = slice_key("        nop\n", "v1:as:-arch:arm64");
        assert!(!reuse_in(&directory, miss, &destination), "nothing was published");
        fs::write(&destination, b"OTHERPROGRAM").expect("assemble the new slice");
        assert_eq!(
            fs::read(directory.join(cache_name(hit))).expect("read entry"),
            b"OBJECTBYTES",
            "the entry must keep its own bytes"
        );
        assert!(reuse_in(&directory, hit, &directory.join("again.o")));
        let _ = fs::remove_dir_all(&directory);
    }

    /// Publishing replaces an entry that no longer matches its sidecar instead of keeping it.
    #[test]
    fn publishing_repairs_a_corrupted_entry() {
        let directory = scratch("repair");
        let source = directory.join("slice0.o");
        fs::write(&source, b"OBJECTBYTES").expect("write source object");
        let key = slice_key("        ret\n", "v1:as:-arch:arm64");
        publish_in(&directory, key, &source);
        fs::write(directory.join(cache_name(key)), b"CORRUPTED!!").expect("tamper");
        assert!(!reuse_in(&directory, key, &directory.join("a.o")));

        publish_in(&directory, key, &source);
        let restored = directory.join("b.o");
        assert!(reuse_in(&directory, key, &restored), "the repaired entry must be reused");
        assert_eq!(fs::read(&restored).expect("read restored"), b"OBJECTBYTES");
        let _ = fs::remove_dir_all(&directory);
    }

    /// Pruning must respect the bound, keep this build's entries, and leave
    /// unrelated files alone.
    #[test]
    fn pruning_keeps_the_active_entries_and_ignores_foreign_files() {
        let directory = scratch("prune");
        let foreign = directory.join("not-ours.txt");
        fs::write(&foreign, b"leave me").expect("write foreign");
        let mut keys = Vec::new();
        for index in 0..(MAX_ASM_CACHE_OBJECTS + 8) {
            let key = slice_key(&format!("slice {index}\n"), "v1:as:-arch:arm64");
            let source = directory.join(format!("in{index}.o"));
            fs::write(&source, format!("bytes {index}")).expect("write object");
            publish_in(&directory, key, &source);
            let _ = fs::remove_file(&source);
            keys.push(key);
        }
        // Keep the last eight, which stand for the slices this build just used.
        let active: Vec<SliceKey> = keys[keys.len() - 8..].to_vec();
        prune_in(&directory, &active);

        let remaining = fs::read_dir(&directory)
            .expect("read directory")
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(name_is_canonical)
            })
            .count();
        assert!(
            remaining <= MAX_ASM_CACHE_OBJECTS,
            "pruning must bring the cache back to its bound, found {remaining}"
        );
        for key in active {
            assert!(
                directory.join(cache_name(key)).exists(),
                "an entry this build used must survive pruning"
            );
        }
        assert!(foreign.exists(), "an unrelated file must never be pruned");
        let _ = fs::remove_dir_all(&directory);
    }
}
