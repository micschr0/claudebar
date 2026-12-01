//! Patches the `statusLine` key of Claude Code's `settings.json` — a
//! foreign, user-owned config file (not claudebar's own TOML) — to point at
//! `claudebar render`, without disturbing any other key.
//!
//! Unlike [`crate::model::Config`] (and `InputData::parse`), this module
//! intentionally does **not** follow the "infallible parse" philosophy:
//! malformed input here must surface as a typed error, per CLAUDE.md's Error
//! Handling conventions, rather than silently degrading to a default.

mod permissions;

use serde_json::Value;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The command wired into `statusLine`. A fixed constant, never built by
/// formatting external/user input into the JSON `command` field.
pub const STATUSLINE_COMMAND: &str = "claudebar render";

/// Nerd Font check: look for .ttf/.otf files with "Nerd" or "nerd" in their name.
/// Uses `fc-list` if available; falls back to scanning common font dirs.
#[must_use]
pub fn check_nerd_font() -> bool {
    // Try fc-list first — fastest and most accurate.
    if let Ok(output) = std::process::Command::new("fc-list")
        .arg(":family")
        .output()
        && let Ok(stdout) = String::from_utf8(output.stdout)
        && stdout.to_lowercase().contains("nerd")
    {
        return true;
    }

    let home = std::env::var_os("HOME").map(PathBuf::from);
    font_directories(home.as_deref())
        .iter()
        .any(|path| directory_has_nerd_font(path))
}

fn font_directories(home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
        PathBuf::from("/Library/Fonts"),
        PathBuf::from("/System/Library/Fonts"),
    ];
    if let Some(home) = home.filter(|home| !home.as_os_str().is_empty()) {
        dirs.extend([
            home.join(".local/share/fonts"),
            home.join(".fonts"),
            home.join("Library/Fonts"),
        ]);
    }
    dirs
}

fn directory_has_nerd_font(path: &Path) -> bool {
    let mut pending = vec![path.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            // Do not descend into directory symlinks, which can form cycles.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(path);
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if (name.ends_with(".ttf") || name.ends_with(".otf"))
                && name.contains("nerd")
                && path.is_file()
            {
                return true;
            }
        }
    }
    false
}

/// Errors surfaced when reading, parsing, or writing settings.json.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("settings i/o error: {0}")]
    Io(String),
    #[error("settings parse error: {0}")]
    Parse(String),
    #[error("settings changed since they were read — rerun setup to review the change")]
    Changed,
}

impl From<io::Error> for SetupError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

/// Outcome of comparing the current `statusLine` value to the desired one.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// `statusLine` already equals the desired value — nothing to do.
    AlreadyConfigured,
    /// `statusLine` is absent (`previous: None`), or differs but `--force`
    /// was passed (`previous: Some(existing)`) — safe/requested to write.
    WillSet { previous: Option<Value> },
    /// `statusLine` differs from the desired value and `--force` was not
    /// passed — refuse to overwrite.
    Conflict { existing: Value },
}

/// Resolve the settings.json path: `$SETTINGS` env var (non-empty) wins;
/// else `$HOME/.claude/settings.json`; `None` if neither resolvable.
#[must_use]
pub fn default_settings_path() -> Option<PathBuf> {
    std::env::var_os("SETTINGS")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".claude").join("settings.json"))
        })
}

/// The desired `statusLine` value. A custom binary path is single-quoted for
/// the shell, with embedded single quotes escaped; the default remains unchanged.
#[must_use]
pub fn desired_status_line(binary_path: Option<&str>) -> Value {
    let command = match binary_path {
        Some(path) => format!("'{}' render", path.replace('\'', "'\\''")),
        None => STATUSLINE_COMMAND.to_string(),
    };
    serde_json::json!({
        "type": "command",
        "command": command,
    })
}

/// Load `settings.json` from `path`. A missing file yields an empty JSON
/// object (there is nothing to merge into yet). A present file that is not
/// valid JSON, or whose root is not a JSON object, is a real error the
/// caller must surface — never silently discarded.
///
/// # Errors
///
/// Returns `SetupError::Parse` when the file contains invalid JSON or its
/// root is not an object, and `SetupError::Io` when the file exists but
/// cannot be read for any other reason.
#[must_use = "parse errors must be surfaced, not silently discarded"]
pub fn load_settings(path: &Path) -> Result<Value, SetupError> {
    SettingsSnapshot::read(path)?.parse()
}

/// Compare the current `statusLine` value in `settings` to `desired`.
#[must_use]
pub fn classify(settings: &Value, desired: &Value, force: bool) -> Outcome {
    match settings.get("statusLine") {
        None => Outcome::WillSet { previous: None },
        Some(existing) if existing == desired => Outcome::AlreadyConfigured,
        Some(existing) if force => Outcome::WillSet {
            previous: Some(existing.clone()),
        },
        Some(existing) => Outcome::Conflict {
            existing: existing.clone(),
        },
    }
}

/// Set `settings["statusLine"] = desired` in place, leaving every other key
/// untouched.
///
/// # Panics
///
/// Panics if `settings` is not a `Value::Object` — callers must only ever
/// pass a value obtained from [`load_settings`], which guarantees this.
pub fn apply(settings: &mut Value, desired: Value) {
    settings
        .as_object_mut()
        .expect("settings must be a JSON object (guaranteed by load_settings)")
        .insert("statusLine".to_string(), desired);
}

/// Build the backup path for `path`: appends `.bak-{now}` to the file name.
/// Pure — no filesystem access, so directly unit-testable with a fixed `now`.
#[must_use]
pub fn backup_path(path: &Path, now: i64) -> PathBuf {
    let mut name = path
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_default();
    name.push(format!(".bak-{now}"));
    path.with_file_name(name)
}

/// Back up the current contents of `path` to a new file.
///
/// # Errors
///
/// Returns an error when the settings cannot be read or backed up safely.
#[must_use = "the backup path must be reported to the user, and copy failures must be surfaced"]
pub fn backup_settings(path: &Path, now: i64) -> Result<PathBuf, SetupError> {
    SettingsSnapshot::read(path)?
        .backup(now)?
        .ok_or_else(|| io::Error::from(ErrorKind::NotFound).into())
}

/// Write pretty JSON and a trailing newline by replacing the file atomically.
/// Existing symlinks are followed, and new files request mode 0600.
///
/// # Errors
///
/// Returns an error if the file cannot be replaced safely, including when
/// the destination has hard links or is changed by another writer.
#[must_use = "ignoring the save result means settings.json is silently not persisted"]
pub fn save_settings(path: &Path, value: &Value) -> Result<(), SetupError> {
    SettingsSnapshot::read(path)?.save(value)
}

/// The exact settings read for a setup preview and its subsequent commit.
pub struct SettingsSnapshot {
    path: PathBuf,
    destination: PathBuf,
    existing: Option<ExistingSettings>,
}

struct ExistingSettings {
    file: File,
    metadata: Metadata,
    bytes: Vec<u8>,
}

impl SettingsSnapshot {
    /// Capture the destination, original bytes and file identity.
    ///
    /// # Errors
    ///
    /// Returns an error if an existing destination cannot be read as a regular file.
    pub fn read(path: &Path) -> Result<Self, SetupError> {
        let destination = settings_destination(path)?;
        let existing = match fs::symlink_metadata(&destination) {
            Ok(metadata) if metadata.is_file() => {
                let mut file = File::open(&destination)?;
                let metadata = file.metadata()?;
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes)?;
                Some(ExistingSettings {
                    file,
                    metadata,
                    bytes,
                })
            }
            Ok(_) => {
                return Err(SetupError::Io(
                    "settings destination is not a regular file".into(),
                ));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        Ok(Self {
            path: path.to_path_buf(),
            destination,
            existing,
        })
    }

    /// Parse the captured bytes, treating an absent file as an empty object.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid JSON or a non-object root.
    pub fn parse(&self) -> Result<Value, SetupError> {
        let Some(existing) = &self.existing else {
            return Ok(serde_json::json!({}));
        };
        let text = std::str::from_utf8(&existing.bytes)
            .map_err(|error| io::Error::new(ErrorKind::InvalidData, error))?;
        let value: Value =
            serde_json::from_str(text).map_err(|error| SetupError::Parse(error.to_string()))?;
        if !value.is_object() {
            return Err(SetupError::Parse(
                "settings.json root is not a JSON object".into(),
            ));
        }
        Ok(value)
    }

    /// Back up the confirmed bytes in an owner-only file, or return `None` if absent.
    ///
    /// # Errors
    ///
    /// Returns an error if the snapshot changed or the backup cannot be created.
    pub fn backup(&self, now: i64) -> Result<Option<PathBuf>, SetupError> {
        self.check_current()?;
        let Some(existing) = &self.existing else {
            return Ok(None);
        };
        let base = backup_path(&self.path, now);
        let staged = StagedFile::write(&base, &existing.bytes, StagingPermissions::Backup)?;
        let mut backup = base.clone();
        let mut suffix = 1_u64;
        loop {
            match fs::hard_link(&staged.0, &backup) {
                Ok(()) => return Ok(Some(backup)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    let mut name = base.as_os_str().to_os_string();
                    name.push(format!("-{suffix}"));
                    backup = PathBuf::from(name);
                    suffix += 1;
                }
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Save a replacement only while the confirmed snapshot still matches.
    ///
    /// # Errors
    ///
    /// Returns an error if the settings changed, have hard links, or cannot be written.
    pub fn save(&self, value: &Value) -> Result<(), SetupError> {
        self.check_current()?;
        if let Some(existing) = &self.existing {
            if existing.metadata.nlink() > 1 {
                return Err(SetupError::Io(
                    "settings has hard links; cannot replace it atomically without breaking the aliases".into(),
                ));
            }
            // Renaming in a writable directory must not bypass file write permissions.
            OpenOptions::new().write(true).open(&self.destination)?;
        }
        let mut body = serde_json::to_string_pretty(value)
            .map_err(|error| SetupError::Parse(error.to_string()))?;
        body.push('\n');
        fs::create_dir_all(parent(&self.path))?;
        let mut staged = StagedFile::write(
            &self.destination,
            body.as_bytes(),
            StagingPermissions::Settings(self.existing.as_ref()),
        )?;
        // shortcut: revalidate just before publishing; plain rename cannot compare-and-swap
        // against another writer that does not cooperate.
        self.check_current()?;
        if self.existing.is_some() {
            fs::rename(&staged.0, &self.destination)?;
            staged.0.clear();
        } else if let Err(error) = fs::hard_link(&staged.0, &self.destination) {
            if error.kind() == ErrorKind::AlreadyExists {
                return Err(SetupError::Changed);
            }
            return Err(error.into());
        }
        Ok(())
    }

    fn check_current(&self) -> Result<(), SetupError> {
        let current = Self::read(&self.path)?;
        let unchanged = match (&self.existing, &current.existing) {
            (None, None) => true,
            (Some(old), Some(new)) => {
                let (old_meta, new_meta) = (&old.metadata, &new.metadata);
                old_meta.dev() == new_meta.dev()
                    && old_meta.ino() == new_meta.ino()
                    && old_meta.ctime() == new_meta.ctime()
                    && old_meta.ctime_nsec() == new_meta.ctime_nsec()
                    && old_meta.nlink() == new_meta.nlink()
                    && old.bytes == new.bytes
            }
            _ => false,
        };
        if unchanged && self.destination == current.destination {
            Ok(())
        } else {
            Err(SetupError::Changed)
        }
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

// Canonicalize through existing directories, even if a suffix is missing.
fn resolve_parent(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let name = path.file_name().ok_or(error)?;
            Ok(resolve_parent(parent(path))?.join(name))
        }
        Err(error) => Err(error),
    }
}

fn settings_destination(path: &Path) -> io::Result<PathBuf> {
    let mut path = std::path::absolute(path)?;
    // Unlike canonicalize, this can follow a chain to a missing final target.
    for _ in 0..=40 {
        let bytes = path.as_os_str().as_encoded_bytes();
        if bytes.ends_with(b"/") || bytes.ends_with(b"/.") {
            return Err(io::Error::other(
                "settings destination is not a regular file",
            ));
        }
        if let Some(name) = path.file_name() {
            path = resolve_parent(parent(&path))?.join(name);
        }
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_symlink() => {
                path = parent(&path).join(fs::read_link(&path)?);
            }
            Ok(_) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(path),
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("too many symlinks resolving settings"))
}

struct StagedFile(PathBuf);

enum StagingPermissions<'a> {
    Backup,
    Settings(Option<&'a ExistingSettings>),
}

impl StagedFile {
    fn write(path: &Path, bytes: &[u8], permissions: StagingPermissions<'_>) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // Keep the staging name distinct from the destination even on case-insensitive filesystems.
        let marker = if path
            .file_name()
            .is_some_and(|name| name.as_encoded_bytes().starts_with(b".-"))
        {
            '_'
        } else {
            '-'
        };
        let (staged, mut file) = loop {
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let temp = parent(path).join(format!(
                ".{marker}claudebar-setup-{}-{sequence}.tmp",
                std::process::id()
            ));
            let opened = match permissions {
                StagingPermissions::Backup => permissions::create_backup(&temp),
                StagingPermissions::Settings(_) => OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&temp),
            };
            match opened {
                Ok(file) => break (Self(temp), file),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        };
        match permissions {
            StagingPermissions::Backup => permissions::restrict_backup(&file)?,
            StagingPermissions::Settings(Some(existing)) => {
                permissions::copy(&existing.file, &existing.metadata, &file)?;
            }
            StagingPermissions::Settings(None) => {}
        }
        file.write_all(bytes)?;
        if let StagingPermissions::Settings(Some(existing)) = permissions {
            file.set_permissions(existing.metadata.permissions())?;
            if file.metadata()?.mode() != existing.metadata.mode() {
                return Err(io::Error::other("could not preserve settings file mode"));
            }
        }
        file.sync_all()?;
        Ok(staged)
    }
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unique temp path; nanos + pid keep parallel test runs from colliding.
    /// No `tempfile` crate — `insta` is the only dev-dependency.
    fn unique_temp_path() -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "claudebar-setup-test-{}-{}.json",
            std::process::id(),
            nanos
        ))
    }

    #[test]

    fn classify_missing_key_will_set_regardless_of_force() {
        let settings = serde_json::json!({});
        let desired = desired_status_line(None);
        assert_eq!(
            classify(&settings, &desired, false),
            Outcome::WillSet { previous: None }
        );
        assert_eq!(
            classify(&settings, &desired, true),
            Outcome::WillSet { previous: None }
        );
    }

    #[test]
    fn classify_matching_key_already_configured_regardless_of_force() {
        let desired = desired_status_line(None);
        let settings = serde_json::json!({ "statusLine": desired.clone() });
        assert_eq!(
            classify(&settings, &desired, false),
            Outcome::AlreadyConfigured
        );
        assert_eq!(
            classify(&settings, &desired, true),
            Outcome::AlreadyConfigured
        );
    }

    #[test]
    fn classify_conflicting_key_without_force_is_conflict() {
        let desired = desired_status_line(None);
        let existing = serde_json::json!({ "type": "command", "command": "other" });
        let settings = serde_json::json!({ "statusLine": existing.clone() });
        assert_eq!(
            classify(&settings, &desired, false),
            Outcome::Conflict { existing }
        );
    }

    #[test]
    fn classify_conflicting_key_with_force_will_set() {
        let desired = desired_status_line(None);
        let existing = serde_json::json!({ "type": "command", "command": "other" });
        let settings = serde_json::json!({ "statusLine": existing.clone() });
        assert_eq!(
            classify(&settings, &desired, true),
            Outcome::WillSet {
                previous: Some(existing)
            }
        );
    }

    #[test]
    fn malformed_existing_json_is_parse_error() {
        // Same style as config.rs's malformed_toml_is_parse_error test.
        let path = unique_temp_path();
        std::fs::write(&path, "not json").unwrap();
        let result = load_settings(&path);
        assert!(
            matches!(result, Err(SetupError::Parse(_))),
            "expected Parse error, got: {result:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn non_object_root_is_parse_error() {
        let path = unique_temp_path();
        std::fs::write(&path, "[1, 2, 3]").unwrap();
        let result = load_settings(&path);
        assert!(
            matches!(result, Err(SetupError::Parse(_))),
            "expected Parse error, got: {result:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_file_loads_as_empty_object() {
        let path = unique_temp_path();
        let result = load_settings(&path);
        assert_eq!(result.unwrap(), Value::Object(serde_json::Map::new()));
    }

    #[test]
    fn save_then_load_roundtrips() {
        let path = unique_temp_path();
        let mut value = serde_json::json!({ "otherKey": true });
        apply(&mut value, desired_status_line(None));
        save_settings(&path, &value).unwrap();
        let loaded = load_settings(&path).unwrap();
        assert_eq!(loaded, value);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_refuses_to_break_hardlink_and_preserves_backup() {
        let path = unique_temp_path();
        let hardlink = path.with_extension("hardlink");
        std::fs::write(&path, "{\"otherKey\":true}").unwrap();
        std::fs::hard_link(&path, &hardlink).unwrap();
        let inode = std::fs::metadata(&path).unwrap().ino();
        let backup = backup_settings(&path, 42).unwrap();
        let error =
            save_settings(&path, &serde_json::json!({"otherKey": true, "new": 1})).unwrap_err();
        assert!(error.to_string().contains("hard links"), "{error}");
        assert_eq!(std::fs::metadata(&path).unwrap().ino(), inode);
        assert_eq!(std::fs::metadata(&hardlink).unwrap().ino(), inode);
        for file in [&path, &hardlink, &backup] {
            assert_eq!(
                std::fs::read_to_string(file).unwrap(),
                "{\"otherKey\":true}"
            );
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(hardlink).unwrap();
        std::fs::remove_file(backup).unwrap();
    }

    #[test]
    fn save_preserves_permissions_and_symlink() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = unique_temp_path();
        std::fs::create_dir(&dir).unwrap();
        let target = dir.join("target.json");
        let link = dir.join("settings.json");
        let middle = dir.join("middle");
        std::fs::write(&target, "{}").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o640)).unwrap();
        symlink("middle", &link).unwrap();
        symlink("target.json", &middle).unwrap();
        let value = serde_json::json!({"new": 1});
        save_settings(&link, &value).unwrap();
        assert_eq!(std::fs::read_link(&link).unwrap(), PathBuf::from("middle"));
        assert_eq!(
            std::fs::read_link(middle).unwrap(),
            PathBuf::from("target.json")
        );
        assert_eq!(load_settings(&target).unwrap(), value);
        assert_eq!(
            std::fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o640
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_creates_missing_target_and_preserves_symlink_chain() {
        use std::os::unix::fs::symlink;

        let dir = unique_temp_path();
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        let middle = dir.join("middle");
        symlink("middle", &path).unwrap();
        symlink(dir.join("missing.json"), &middle).unwrap();
        let value = serde_json::json!({"new": 1});
        save_settings(&path, &value).unwrap();
        assert_eq!(std::fs::read_link(&path).unwrap(), PathBuf::from("middle"));
        assert_eq!(
            std::fs::read_link(&middle).unwrap(),
            dir.join("missing.json")
        );
        assert_eq!(load_settings(&dir.join("missing.json")).unwrap(), value);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_rejects_symlink_cycle_without_replacing_links() {
        use std::os::unix::fs::symlink;

        let dir = unique_temp_path();
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        let middle = dir.join("middle");
        symlink("middle", &path).unwrap();
        symlink("settings.json", &middle).unwrap();
        assert!(matches!(
            save_settings(&path, &serde_json::json!({})),
            Err(SetupError::Io(_))
        ));
        assert_eq!(std::fs::read_link(&path).unwrap(), PathBuf::from("middle"));
        assert_eq!(
            std::fs::read_link(&middle).unwrap(),
            PathBuf::from("settings.json")
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_rejects_directory_destination_without_changing_it() {
        let dir = unique_temp_path();
        let path = dir.join("settings.json");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("sentinel"), "untouched").unwrap();
        assert!(matches!(
            save_settings(&path, &serde_json::json!({})),
            Err(SetupError::Io(_))
        ));
        assert_eq!(
            std::fs::read_to_string(path.join("sentinel")).unwrap(),
            "untouched"
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn font_directories_include_macos_and_linux_locations() {
        let dirs = font_directories(Some(Path::new("/test-home")));
        for path in [
            "/Library/Fonts",
            "/System/Library/Fonts",
            "/test-home/Library/Fonts",
            "/usr/share/fonts",
            "/usr/local/share/fonts",
            "/test-home/.fonts",
            "/test-home/.local/share/fonts",
        ] {
            assert!(dirs.contains(&PathBuf::from(path)), "missing {path}");
        }
        assert!(font_directories(None).iter().all(|path| path.is_absolute()));
        assert_eq!(
            font_directories(None),
            font_directories(Some(Path::new("")))
        );
    }

    #[test]
    fn font_fallback_recognizes_font_files_only() {
        let dir = unique_temp_path();
        assert!(!directory_has_nerd_font(&dir));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("NerdFont.txt"), "").unwrap();
        std::fs::write(dir.join("Regular.ttf"), "").unwrap();
        std::fs::create_dir(dir.join("NerdDirectory.otf")).unwrap();
        assert!(!directory_has_nerd_font(&dir));
        for name in ["TestNerdFont.TTF", "testnerdfont.otf"] {
            let path = dir.join(name);
            std::fs::write(&path, "").unwrap();
            assert!(directory_has_nerd_font(&dir));
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn font_fallback_finds_fonts_in_subdirectories_without_following_directory_links() {
        let dir = unique_temp_path();
        let fonts = dir.join("Library/Fonts");
        let nested = fonts.join("collection");
        let outside = dir.join("outside");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir(&outside).unwrap();
        let font = outside.join("TestNerdFont.ttf");
        std::fs::write(&font, "").unwrap();
        std::os::unix::fs::symlink(&outside, nested.join("linked-directory")).unwrap();
        std::os::unix::fs::symlink(&fonts, nested.join("cycle")).unwrap();
        assert!(!directory_has_nerd_font(&fonts));

        std::os::unix::fs::symlink(&font, nested.join("TestNerdFont.ttf")).unwrap();
        assert!(directory_has_nerd_font(&fonts));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn apply_preserves_unrelated_keys() {
        let mut settings = serde_json::json!({ "otherKey": true });
        apply(&mut settings, desired_status_line(None));
        assert_eq!(settings["otherKey"], serde_json::json!(true));
        assert_eq!(settings["statusLine"], desired_status_line(None));
    }

    #[test]
    fn backup_path_appends_bak_timestamp() {
        let path = PathBuf::from("/tmp/settings.json");
        let backup = backup_path(&path, 1_751_500_000);
        assert_eq!(backup, PathBuf::from("/tmp/settings.json.bak-1751500000"));
    }

    #[test]
    fn backup_settings_copies_file() {
        let path = unique_temp_path();
        std::fs::write(&path, "{}").unwrap();
        use std::os::unix::fs::PermissionsExt;
        for mode in [0o400, 0o644, 0o666] {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            let backup = backup_settings(&path, i64::from(mode)).unwrap();
            assert_eq!(fs::read_to_string(&backup).unwrap(), "{}");
            assert_eq!(fs::metadata(&backup).unwrap().mode() & 0o7777, 0o600);
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o7777, mode);
            fs::remove_file(backup).unwrap();
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn backup_does_not_replace_existing_files_or_follow_symlinks() {
        let dir = unique_temp_path();
        fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        let base = backup_path(&path, 42);
        fs::write(&path, "{}").unwrap();
        std::os::unix::fs::symlink(&path, &base).unwrap();
        let backup = backup_settings(&path, 42).unwrap();
        let another = backup_settings(&path, 42).unwrap();
        assert_eq!(backup, dir.join("settings.json.bak-42-1"));
        assert_eq!(another, dir.join("settings.json.bak-42-2"));
        assert_eq!(fs::read_link(base).unwrap(), path);
        assert_eq!(fs::read_to_string(backup).unwrap(), "{}");
        assert_eq!(fs::read_to_string(another).unwrap(), "{}");
        assert_eq!(fs::read_to_string(path).unwrap(), "{}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn snapshot_rejects_modified_created_or_removed_settings() {
        let dir = unique_temp_path();
        fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        let missing = SettingsSnapshot::read(&path).unwrap();
        fs::write(&path, "{}").unwrap();
        let original = SettingsSnapshot::read(&path).unwrap();
        // Even a formatting-only edit changes the confirmed bytes.
        fs::write(&path, "{ }\n").unwrap();
        let value = serde_json::json!({"new": 1});
        for snapshot in [&original, &missing] {
            assert!(matches!(snapshot.backup(42), Err(SetupError::Changed)));
            assert!(matches!(snapshot.save(&value), Err(SetupError::Changed)));
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ }\n");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_file(&path).unwrap();
        assert!(matches!(original.save(&value), Err(SetupError::Changed)));
        assert!(!path.exists());
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn snapshot_rejects_a_retargeted_dangling_symlink() {
        let dir = unique_temp_path();
        fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        std::os::unix::fs::symlink("old.json", &path).unwrap();
        let snapshot = SettingsSnapshot::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("new.json", &path).unwrap();
        assert!(matches!(
            snapshot.save(&serde_json::json!({"new": 1})),
            Err(SetupError::Changed)
        ));
        assert_eq!(fs::read_link(&path).unwrap(), Path::new("new.json"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn doctor_reports_missing_nerd_font_is_bool() {
        // Structural test: the function must return bool and not panic.
        let _: bool = check_nerd_font();
    }
}
