//! Keep settings replacements and private backups under their own access controls.

use std::fs::{File, Metadata};
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt, fchown};
use std::path::Path;

pub(super) fn restrict_backup(file: &File) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    remove_posix_acl(file)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    if file.metadata()?.mode() & 0o7777 != 0o600 {
        return Err(io::Error::other(
            "could not set owner-only backup permissions",
        ));
    }
    #[cfg(target_os = "macos")]
    check_backup_acl(file)?;
    Ok(())
}

pub(super) fn copy(from: &File, original: &Metadata, to: &File) -> io::Result<()> {
    let staged = to.metadata()?;
    let uid = (staged.uid() != original.uid()).then_some(original.uid());
    let gid = (staged.gid() != original.gid()).then_some(original.gid());
    if uid.is_some() || gid.is_some() {
        fchown(to, uid, gid)?;
    }
    copy_acl(from, to)
}

#[cfg(target_os = "linux")]
pub(super) fn create_backup(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    // POSIX applies mode 0600 as the ACL mask at creation, disabling non-owner access.
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(target_os = "linux")]
const ACCESS_ACL: &std::ffi::CStr = c"system.posix_acl_access";

#[cfg(target_os = "linux")]
fn no_linux_acl(error: &io::Error) -> bool {
    const ENODATA: i32 = 61;
    error.raw_os_error() == Some(ENODATA) || error.kind() == io::ErrorKind::Unsupported
}

#[cfg(target_os = "linux")]
fn remove_posix_acl(file: &File) -> io::Result<()> {
    use std::ffi::{c_char, c_int};
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn fremovexattr(fd: c_int, name: *const c_char) -> c_int;
    }
    // SAFETY: The file descriptor and NUL-terminated attribute name are valid.
    if unsafe { fremovexattr(file.as_raw_fd(), ACCESS_ACL.as_ptr()) } < 0 {
        let error = io::Error::last_os_error();
        if !no_linux_acl(&error) {
            return Err(error);
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn copy_acl(from: &File, to: &File) -> io::Result<()> {
    use std::ffi::{c_char, c_int, c_void};
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn fgetxattr(fd: c_int, name: *const c_char, value: *mut c_void, size: usize) -> isize;
        fn fsetxattr(
            fd: c_int,
            name: *const c_char,
            value: *const c_void,
            size: usize,
            flags: c_int,
        ) -> c_int;
    }

    let name = ACCESS_ACL.as_ptr();
    // SAFETY: The file descriptors and the NUL-terminated attribute name are
    // valid for these calls. Linux permits a null buffer for the size query.
    unsafe {
        let size = fgetxattr(from.as_raw_fd(), name, std::ptr::null_mut(), 0);
        if size < 0 {
            let error = io::Error::last_os_error();
            if no_linux_acl(&error) {
                return remove_posix_acl(to);
            }
            return Err(error);
        } else {
            let mut acl = vec![0_u8; size as usize];
            let len = fgetxattr(from.as_raw_fd(), name, acl.as_mut_ptr().cast(), acl.len());
            if len < 0 {
                return Err(io::Error::last_os_error());
            }
            let acl = acl
                .get(..len as usize)
                .ok_or_else(|| io::Error::other("settings ACL changed while reading it"))?;
            if fsetxattr(to.as_raw_fd(), name, acl.as_ptr().cast(), acl.len(), 0) < 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn create_backup(path: &Path) -> io::Result<File> {
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::os::{fd::FromRawFd, unix::ffi::OsStrExt};

    unsafe extern "C" {
        fn acl_from_text(text: *const c_char) -> *mut c_void;
        fn acl_free(acl: *mut c_void) -> c_int;
        fn filesec_init() -> *mut c_void;
        fn filesec_free(filesec: *mut c_void);
        fn filesec_set_property(
            filesec: *mut c_void,
            property: c_int,
            value: *const c_void,
        ) -> c_int;
        fn openx_np(path: *const c_char, flags: c_int, filesec: *mut c_void) -> c_int;
    }

    // Darwin <sys/fcntl.h>: O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC.
    const CREATE_FLAGS: c_int = 0x0001 | 0x0200 | 0x0800 | 0x01000000;
    const FILESEC_MODE: c_int = 4;
    const FILESEC_ACL: c_int = 5;
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mode: u16 = 0o600; // Darwin mode_t
    // SAFETY: All pointers refer to NUL-terminated strings, live value storage
    // of the type required by the property, or owned Darwin ACL/filesec objects.
    unsafe {
        let acl = acl_from_text(c"!#acl 1 no_inherit\n".as_ptr());
        if acl.is_null() {
            return Err(io::Error::last_os_error());
        }
        let filesec = filesec_init();
        let result = if filesec.is_null() {
            Err(io::Error::last_os_error())
        } else {
            // Darwin ACL grants are not masked by chmod. Suppress inheritance
            // atomically at creation, before another process could open the file.
            let result = if filesec_set_property(filesec, FILESEC_MODE, (&raw const mode).cast())
                < 0
                || filesec_set_property(filesec, FILESEC_ACL, (&raw const acl).cast()) < 0
            {
                Err(io::Error::last_os_error())
            } else {
                match openx_np(path.as_ptr(), CREATE_FLAGS, filesec) {
                    fd if fd >= 0 => Ok(File::from_raw_fd(fd)),
                    _ => Err(io::Error::last_os_error()),
                }
            };
            filesec_free(filesec);
            result
        };
        acl_free(acl);
        result
    }
}

#[cfg(target_os = "macos")]
fn check_backup_acl(file: &File) -> io::Result<()> {
    use std::ffi::{c_int, c_void};
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn acl_get_fd(fd: c_int) -> *mut c_void;
        fn acl_get_entry(acl: *mut c_void, entry_id: c_int, entry: *mut *mut c_void) -> c_int;
        fn acl_free(acl: *mut c_void) -> c_int;
    }

    const ACL_FIRST_ENTRY: c_int = 0;
    const EINVAL: i32 = 22;
    // SAFETY: The descriptor and output pointer are valid. A returned ACL
    // belongs to this function and is freed after inspection.
    unsafe {
        let acl = acl_get_fd(file.as_raw_fd());
        if acl.is_null() {
            let error = io::Error::last_os_error();
            return if error.kind() == io::ErrorKind::NotFound {
                Ok(())
            } else {
                Err(error)
            };
        }
        let mut entry = std::ptr::null_mut();
        let result = if acl_get_entry(acl, ACL_FIRST_ENTRY, &mut entry) == 0 {
            Err(io::Error::other(
                "backup staging file unexpectedly has ACL entries",
            ))
        } else {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(EINVAL) {
                Ok(()) // Darwin reports EINVAL for the first entry of an empty ACL.
            } else {
                Err(error)
            }
        };
        acl_free(acl);
        result
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(super) fn create_backup(_path: &Path) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "cannot create a private settings backup on this platform",
    ))
}

#[cfg(target_os = "macos")]
fn copy_acl(from: &File, to: &File) -> io::Result<()> {
    use std::ffi::{c_int, c_void};
    use std::os::fd::AsRawFd;

    unsafe extern "C" {
        fn acl_get_fd(fd: c_int) -> *mut c_void;
        fn acl_init(count: c_int) -> *mut c_void;
        fn acl_set_fd(fd: c_int, acl: *mut c_void) -> c_int;
        fn acl_free(acl: *mut c_void) -> c_int;
    }

    // SAFETY: The descriptors stay open; only owned, non-null ACL objects
    // from Darwin's ACL API are passed to acl_set_fd or acl_free.
    unsafe {
        let mut acl = acl_get_fd(from.as_raw_fd());
        if acl.is_null() {
            let error = io::Error::last_os_error();
            if !matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::Unsupported
            ) {
                return Err(error);
            }
            let inherited = acl_get_fd(to.as_raw_fd());
            if inherited.is_null() {
                let error = io::Error::last_os_error();
                return match error.kind() {
                    io::ErrorKind::NotFound | io::ErrorKind::Unsupported => Ok(()),
                    _ => Err(error),
                };
            }
            acl_free(inherited);
            acl = acl_init(0);
            if acl.is_null() {
                return Err(io::Error::last_os_error());
            }
        }
        let result = if acl_set_fd(to.as_raw_fd(), acl) == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        };
        acl_free(acl);
        result
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn copy_acl(_from: &File, _to: &File) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "cannot preserve settings ACLs on this platform",
    ))
}
