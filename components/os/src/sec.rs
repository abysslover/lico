//! Windows NTFS file/directory ownership inspection and owner-only DACL restriction.
#![allow(clippy::all, non_snake_case)]

use crate::sys::{user_of, EqualSid, GetCurrentProcess, wine_trial};
use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

const SE_FILE_OBJECT: u32 = 1;
const OWNER_SECURITY_INFORMATION: u32 = 0x0000_0001;
const DACL_SECURITY_INFORMATION: u32 = 0x0000_0004;
const PROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x8000_0000;
const SDDL_REVISION_1: u32 = 1;

#[link(name = "advapi32")]
extern "system" {
    fn ConvertSidToStringSidW(sid: *const c_void, out: *mut *mut u16) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl: *const u16, rev: u32, sd: *mut *mut c_void, size: *mut u32) -> i32;
    fn GetSecurityDescriptorDacl(sd: *const c_void, present: *mut i32, dacl: *mut *mut c_void, defaulted: *mut i32) -> i32;
    fn SetNamedSecurityInfoW(name: *mut u16, kind: u32, info: u32, owner: *mut c_void, group: *mut c_void, dacl: *mut c_void, sacl: *mut c_void) -> u32;
    fn GetNamedSecurityInfoW(
        name: *const u16,
        kind: u32,
        info: u32,
        owner: *mut *mut c_void,
        group: *mut *mut c_void,
        dacl: *mut *mut c_void,
        sacl: *mut *mut c_void,
        sd: *mut *mut c_void,
    ) -> u32;
}
#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(ptr: *mut c_void) -> *mut c_void;
}

fn current_sid_string() -> io::Result<String> {
    let me = user_of(unsafe { GetCurrentProcess() }).ok_or_else(io::Error::last_os_error)?;
    let mut ptr: *mut u16 = std::ptr::null_mut();
    if unsafe { ConvertSidToStringSidW(me[0] as *const c_void, &mut ptr) } == 0 || ptr.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut len = 0usize;
    unsafe {
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        LocalFree(ptr.cast());
        Ok(s)
    }
}

/// Applies a protected owner-only NTFS DACL (current user + SYSTEM, no inheritance) to `path`.
pub fn restrict_owner_only(path: &Path) -> io::Result<()> {
    let is_dir = std::fs::symlink_metadata(path)?.is_dir();
    let sid = current_sid_string()?;
    let flags = if is_dir { "OICI" } else { "" };
    let sddl = format!("D:P(A;{flags};FA;;;{sid})(A;{flags};FA;;;SY)");
    let sddl_w: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
    let mut path_w: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut sd: *mut c_void = std::ptr::null_mut();
    if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl_w.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut()) } == 0 || sd.is_null() {
        return Err(io::Error::last_os_error());
    }
    let (mut present, mut dacl, mut defaulted) = (0i32, std::ptr::null_mut(), 0i32);
    let ok = unsafe { GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted) } != 0 && present != 0;
    let res = if ok {
        let code = unsafe {
            SetNamedSecurityInfoW(
                path_w.as_mut_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                dacl,
                std::ptr::null_mut(),
            )
        };
        if code == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(code as i32)) }
    } else {
        Err(io::Error::last_os_error())
    };
    unsafe { LocalFree(sd) };
    res
}

/// Checks whether the NTFS owner SID of `path` matches the current process user SID.
pub fn path_is_mine(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    if wine_trial() {
        return true;
    }
    let Some(mine) = user_of(unsafe { GetCurrentProcess() }) else {
        return false;
    };
    let path_w: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let (mut owner, mut sd) = (std::ptr::null_mut(), std::ptr::null_mut());
    let code = unsafe {
        GetNamedSecurityInfoW(
            path_w.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut sd,
        )
    };
    if code != 0 || owner.is_null() {
        if !sd.is_null() {
            unsafe { LocalFree(sd) };
        }
        return false;
    }
    let same = unsafe { EqualSid(owner, mine[0] as *const c_void) } != 0;
    if !sd.is_null() {
        unsafe { LocalFree(sd) };
    }
    same
}
