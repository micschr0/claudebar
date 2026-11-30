//! Preserve the access controls of an existing settings file on its replacement.

use std::fs::{File, Metadata};
use std::io;
use std::os::unix::fs::{MetadataExt, fchown};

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
        fn fremovexattr(fd: c_int, name: *const c_char) -> c_int;
    }

    const ENODATA: i32 = 61;
    let name = c"system.posix_acl_access".as_ptr();
    // SAFETY: The file descriptors and the NUL-terminated attribute name are
    // valid for these calls. Linux permits a null buffer for the size query.
    unsafe {
        let size = fgetxattr(from.as_raw_fd(), name, std::ptr::null_mut(), 0);
        if size < 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ENODATA) && error.kind() != io::ErrorKind::Unsupported {
                return Err(error);
            }
            // Existing files must not acquire an ACL from the staging directory.
            if fremovexattr(to.as_raw_fd(), name) < 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ENODATA)
                    && error.kind() != io::ErrorKind::Unsupported
                {
                    return Err(error);
                }
            }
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
