//! Regressions for setup and edit shell command handling.
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "claudebar_cli_config_{name}_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_claudebar"))
}

fn setup(path: &Path, args: &[&str]) -> Output {
    bin()
        .arg("setup")
        .arg("--config")
        .arg(path.with_extension("toml"))
        .arg("--settings-path")
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn setup_short_write_preserves_settings_and_backup() {
    let dir = temp_dir("short_write");
    let settings = dir.join("settings.json");
    let original = b"{\"unrelated\":true}\n";
    fs::write(&settings, original).unwrap();
    fs::set_permissions(&settings, fs::Permissions::from_mode(0o644)).unwrap();
    let output = Command::new("sh")
        // The size limit also applies to the child's LLVM profile at exit.
        .env("LLVM_PROFILE_FILE", "/dev/null")
        .args(["-c", "trap '' XFSZ; ulimit -f 1; exec \"$@\"", "sh"])
        .arg(env!("CARGO_BIN_EXE_claudebar"))
        .args(["setup", "--yes", "--settings-path"])
        .arg(&settings)
        .arg("--config")
        .arg(dir.join("config.toml"))
        .args(["--binary-path", &"x".repeat(8192)])
        .output()
        .unwrap();
    let actual = fs::read(&settings).unwrap();
    let backups: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .as_encoded_bytes()
                .starts_with(b"settings.json.bak-")
        })
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read(&backups[0]).unwrap(), original);
    assert_eq!(
        fs::metadata(&backups[0]).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(&settings).unwrap().permissions().mode() & 0o777,
        0o644
    );
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("(os error 27)"),
        "expected the forced file-size error, got {output:?}"
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
    assert!(
        actual == original,
        "failed commit changed settings ({} bytes)",
        actual.len()
    );
}

#[test]
fn setup_can_create_a_destination_named_like_its_staging_file() {
    let dir = temp_dir("staging_name");
    let output = Command::new("sh")
        .args([
            "-c",
            "exec \"$1\" setup --yes --config \"$2/config.toml\" --settings-path \"$2/.-claudebar-setup-$$-0.tmp\"",
            "sh",
            env!("CARGO_BIN_EXE_claudebar"),
        ])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let mut entries = fs::read_dir(&dir).unwrap();
    let created = entries.next().unwrap().unwrap().path();
    assert!(entries.next().is_none());
    assert_eq!(
        claudebar::setup::load_settings(&created).unwrap()["statusLine"],
        claudebar::setup::desired_status_line(None)
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn setup_and_smoke_samples_do_not_write_render_state() {
    let dir = temp_dir("sample");
    let config = dir.join("config.toml");
    let settings = dir.join("settings.json");
    fs::write(
        &config,
        "segments = [\"rate-limits\", \"burn\", \"model\"]\n\
         [thresholds]\nlimit_sync = true\nfloat = true\n",
    )
    .unwrap();
    let mut smoke = bin();
    smoke.arg("smoke");
    let mut setup = bin();
    setup
        .args(["setup", "--config"])
        .arg(&config)
        .arg("--settings-path")
        .arg(&settings)
        .arg("-y");
    for (name, mut command) in [("smoke", smoke), ("setup", setup)] {
        let output = command
            .env("HOME", &dir)
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("CLAUDEBAR_BURN_FILE", dir.join("burn"))
            .env("CLAUDEBAR_LIMIT_SYNC_DIR", dir.join("limits"))
            .env("PATH", &dir) // Prevent a real curl call if the old code launches an update.
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("Opus 4.8"));
        for artifact in ["config", "cache", "burn", "limits", ".claude"] {
            assert!(
                !dir.join(artifact).exists(),
                "{name} sample wrote {artifact}"
            );
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn live_render_records_burn_and_both_rate_limit_windows() {
    let dir = temp_dir("live");
    let config_dir = dir.join("config/claudebar");
    fs::create_dir_all(&config_dir).unwrap();
    fs::write(
        config_dir.join("config.toml"),
        "segments = [\"rate-limits\", \"burn\"]\n[thresholds]\nlimit_sync = true\n",
    )
    .unwrap();
    fs::write(
        config_dir.join("update-check.json"),
        r#"{"checked_at":9223372036854775807,"latest":null}"#,
    )
    .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let reset_5h = now + 3600;
    let reset_7d = now + 86_400;
    let input = format!(
        r#"{{"rate_limits":{{
            "five_hour":{{"used_percentage":48,"resets_at":{reset_5h}}},
            "seven_day":{{"used_percentage":88,"resets_at":{reset_7d}}}
        }}}}"#
    );
    let mut child = bin()
        .arg("render")
        .env("HOME", &dir)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("CLAUDEBAR_BURN_FILE", dir.join("burn"))
        .env("CLAUDEBAR_LIMIT_SYNC_DIR", dir.join("limits"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let burn = fs::read_to_string(dir.join("burn")).unwrap();
    assert!(burn.ends_with(&format!("\t48.000\t{reset_5h}\n")));
    for (window, reset, pct) in [("5h", reset_5h, 48), ("7d", reset_7d, 88)] {
        assert_eq!(
            fs::read_to_string(dir.join(format!("limits/limit-{window}"))).unwrap(),
            format!("{reset}\t{pct}.000\n")
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn setup_creates_settings_with_private_mode_respecting_umask() {
    for (mask, expected) in [("000", 0o600), ("200", 0o400)] {
        let dir = temp_dir(mask);
        let settings = dir.join("settings.json");
        let output = Command::new("sh")
            .arg("-c")
            .arg("umask \"$1\"; exec \"$2\" setup --config \"$3\" --settings-path \"$4\" -y")
            .arg("sh")
            .arg(mask)
            .arg(env!("CARGO_BIN_EXE_claudebar"))
            .arg(dir.join("config.toml"))
            .arg(&settings)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            fs::metadata(&settings).unwrap().permissions().mode() & 0o777,
            expected
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(target_os = "linux")]
mod acl_tests {
    use super::*;
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};

    unsafe extern "C" {
        fn setxattr(
            path: *const c_char,
            name: *const c_char,
            value: *const c_void,
            size: usize,
            flags: c_int,
        ) -> c_int;
        fn getxattr(
            path: *const c_char,
            name: *const c_char,
            value: *mut c_void,
            size: usize,
        ) -> isize;
    }

    fn acl(uid: u32, user: u16, mask: u16) -> Vec<u8> {
        let mut bytes = 2_u32.to_le_bytes().to_vec();
        for (tag, permissions, id) in [
            (1_u16, user, u32::MAX),
            (2, 4, uid),
            (4, 4, u32::MAX),
            (16, mask, u32::MAX),
            (32, 0, u32::MAX),
        ] {
            bytes.extend(tag.to_le_bytes());
            bytes.extend(permissions.to_le_bytes());
            bytes.extend(id.to_le_bytes());
        }
        bytes
    }

    fn set_acl(path: &Path, name: &CStr, value: &[u8]) -> std::io::Result<()> {
        let path = CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: All pointers are valid for the duration of the call.
        let result = unsafe {
            setxattr(
                path.as_ptr(),
                name.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
            )
        };
        if result == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    fn access_acl(path: &Path) -> std::io::Result<Vec<u8>> {
        let path = CString::new(path.as_os_str().as_bytes()).unwrap();
        let mut value = vec![0; 44];
        // SAFETY: The buffer is writable and its length is passed to getxattr.
        let size = unsafe {
            getxattr(
                path.as_ptr(),
                c"system.posix_acl_access".as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
            )
        };
        if size < 0 {
            return Err(std::io::Error::last_os_error());
        }
        value.truncate(size as usize);
        Ok(value)
    }

    #[test]
    fn backup_does_not_grant_target_or_inherited_acl_access() {
        let dir = temp_dir("backup_acl");
        let target_dir = dir.join("private");
        fs::create_dir(&target_dir).unwrap();
        fs::set_permissions(&target_dir, fs::Permissions::from_mode(0o700)).unwrap();
        let target = target_dir.join("settings.json");
        let bytes = b"{\"unrelated\":true}\n";
        fs::write(&target, bytes).unwrap();
        let owner = fs::metadata(&target).unwrap().uid();
        let other_user = owner ^ 1;
        let target_acl = acl(other_user, 6, 4);
        if let Err(error) = set_acl(&target, c"system.posix_acl_access", &target_acl) {
            assert_eq!(error.kind(), std::io::ErrorKind::Unsupported);
            eprintln!("ACL test skipped: filesystem does not support POSIX ACLs: {error}");
            fs::remove_dir_all(dir).unwrap();
            return;
        }
        set_acl(&dir, c"system.posix_acl_default", &acl(other_user, 7, 4)).unwrap();
        let link = dir.join("settings.json");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let output = setup(&link, &["--yes"]);
        assert!(output.status.success(), "{output:?}");
        let backup = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .as_encoded_bytes()
                    .starts_with(b"settings.json.bak-")
            })
            .expect("setup created a backup beside the symlink");
        assert_eq!(fs::read(&backup).unwrap(), bytes);
        assert_eq!(fs::metadata(&backup).unwrap().mode() & 0o777, 0o600);
        assert_eq!(access_acl(&backup).unwrap_err().raw_os_error(), Some(61)); // ENODATA
        assert_eq!(access_acl(&target).unwrap(), target_acl);
        assert_eq!(fs::metadata(&target).unwrap().mode() & 0o777, 0o640);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn setup_preserves_existing_acl_and_restricts_inherited_acl() {
        let dir = temp_dir("acl");
        let existing = dir.join("existing.json");
        fs::write(&existing, "{}").unwrap();
        let uid = fs::metadata(&existing).unwrap().uid();
        let existing_acl = acl(uid, 6, 4);
        if let Err(error) = set_acl(&existing, c"system.posix_acl_access", &existing_acl) {
            if error.kind() == std::io::ErrorKind::Unsupported {
                eprintln!("ACL test skipped: filesystem does not support POSIX ACLs: {error}");
                fs::remove_dir_all(dir).unwrap();
                return;
            }
            panic!("setting access ACL failed: {error}");
        }
        assert_eq!(access_acl(&existing).unwrap(), existing_acl);
        let before = fs::metadata(&existing).unwrap();
        let output = setup(&existing, &["-y"]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let after = fs::metadata(&existing).unwrap();
        assert_ne!(after.ino(), before.ino());
        assert_eq!(after.mode(), before.mode());
        assert_eq!(access_acl(&existing).unwrap(), existing_acl);

        let inherited = dir.join("inherited");
        fs::create_dir(&inherited).unwrap();
        set_acl(&inherited, c"system.posix_acl_default", &acl(uid, 7, 4))
            .expect("setting default ACL on ACL-capable filesystem");
        let new_file = inherited.join("settings.json");
        let output = setup(&new_file, &["-y"]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            fs::metadata(&new_file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(access_acl(&new_file).unwrap(), acl(uid, 6, 0));
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
#[cfg(target_os = "macos")]
fn backup_suppresses_macos_acl_inheritance() {
    let dir = temp_dir("backup_macos_acl");
    let target_dir = dir.join("private");
    fs::create_dir(&target_dir).unwrap();
    fs::set_permissions(&target_dir, fs::Permissions::from_mode(0o700)).unwrap();
    let target = target_dir.join("settings.json");
    let bytes = b"{\"unrelated\":true}\n";
    fs::write(&target, bytes).unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
    for (path, rule) in [
        (&target, "everyone allow read"),
        (&dir, "everyone allow read,file_inherit"),
    ] {
        let output = Command::new("/bin/chmod")
            .args(["+a", rule])
            .arg(path)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    let acl_listing = |path: &Path| {
        let output = Command::new("/bin/ls")
            .arg("-le")
            .arg(path)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let probe = dir.join("probe");
    fs::write(&probe, "").unwrap();
    assert!(acl_listing(&probe).contains("inherited allow read"));
    let original_acl = acl_listing(&target);
    assert!(original_acl.contains("everyone allow read"));
    let link = dir.join("settings.json");
    std::os::unix::fs::symlink(&target, &link).unwrap();

    let output = setup(&link, &["--yes"]);
    assert!(output.status.success(), "{output:?}");
    let backup = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .as_encoded_bytes()
                .starts_with(b"settings.json.bak-")
        })
        .expect("setup created a backup beside the symlink");
    assert_eq!(fs::read(&backup).unwrap(), bytes);
    assert_eq!(
        fs::metadata(&backup).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(acl_listing(&backup).lines().count(), 1);
    assert_eq!(
        acl_listing(&target).lines().nth(1),
        original_acl.lines().nth(1)
    );
    assert_eq!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        0o644
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn init_creates_private_config_with_permissive_umask() {
    let dir = temp_dir("private_config");
    for (mask, expected) in [("000", 0o600), ("200", 0o400)] {
        let config = dir.join(format!("{mask}.toml"));
        let output = Command::new("sh")
            .args(["-c", "umask \"$1\"; shift; exec \"$@\"", "sh", mask])
            .arg(env!("CARGO_BIN_EXE_claudebar"))
            .args(["init", "--config"])
            .arg(&config)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            fs::metadata(&config).unwrap().permissions().mode() & 0o777,
            expected
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn setup_creates_missing_symlink_target() {
    let dir = temp_dir("dangling_settings");
    let settings = dir.join("settings.json");
    let target = dir.join("target.json");
    std::os::unix::fs::symlink("target.json", &settings).unwrap();
    let out = setup(&settings, &["-y"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read_link(&settings).unwrap(), Path::new("target.json"));
    assert_eq!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o177,
        0
    );
    let written: serde_json::Value = serde_json::from_slice(&fs::read(target).unwrap()).unwrap();
    assert_eq!(written["statusLine"]["command"], "claudebar render");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn setup_quoted_binary_path_executes_with_spaces_apostrophe_and_metacharacters() {
    let dir = temp_dir("binary");
    let executable = dir.join("bin 'safe' $; name");
    let marker = dir.join("called");
    fs::write(
        &executable,
        format!("#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n", marker.display()),
    )
    .unwrap();
    let mut permissions = fs::metadata(&executable).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&executable, permissions).unwrap();
    let settings = dir.join("settings.json");
    let out = setup(
        &settings,
        &["--binary-path", executable.to_str().unwrap(), "-y"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let written: serde_json::Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    let hook = &written["statusLine"]["command"];
    let output = Command::new("sh")
        .arg("-c")
        .arg(hook.as_str().unwrap())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "hook did not execute intended binary"
    );
    assert_eq!(fs::read_to_string(marker).unwrap(), "render");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn edit_editor_flags_and_config_path_are_safe_data() {
    let dir = temp_dir("editor");
    let config = dir.join("config file; touch pwned.toml");
    let capture = dir.join("capture");
    let script = dir.join("editor");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$1\" \"$2\" > '{}'\n",
            capture.display()
        ),
    )
    .unwrap();
    let mut permissions = fs::metadata(&script).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&script, permissions).unwrap();
    let editor = format!("{} --flag", script.display());
    let out = bin()
        .arg("edit")
        .arg("--config")
        .arg(&config)
        .env("EDITOR", editor)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        fs::read_to_string(capture).unwrap(),
        format!("--flag\n{}\n", config.display())
    );
    assert!(!dir.join("pwned.toml").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn edit_propagates_editor_failure() {
    let dir = temp_dir("editor_failure");
    let config = dir.join("config.toml");
    fs::write(&config, "theme = 'tokyo-night'\n").unwrap();
    let out = bin()
        .arg("edit")
        .arg("--config")
        .arg(&config)
        .env("EDITOR", "sh -c 'exit 7'")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("exited with status"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn edit_rejects_malformed_editor_command() {
    let dir = temp_dir("editor_parse");
    let config = dir.join("config.toml");
    fs::write(&config, "theme = 'tokyo-night'\n").unwrap();
    let out = bin()
        .arg("edit")
        .arg("--config")
        .arg(&config)
        .env("EDITOR", "sh -c '")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn setup_print_malformed_json_does_not_write_and_normal_setup_still_backs_up() {
    let dir = temp_dir("malformed");
    let settings = dir.join("settings.json");
    fs::write(&settings, "{ not json").unwrap();
    let print = setup(&settings, &["--print"]);
    assert_eq!(print.status.code(), Some(1));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(&settings).unwrap(), "{ not json");

    let normal = setup(&settings, &["-y"]);
    assert_eq!(normal.status.code(), Some(1));
    let backups: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains(".bak-"))
        .collect();
    assert_eq!(backups.len(), 1);
    fs::remove_dir_all(&dir).unwrap();
}
