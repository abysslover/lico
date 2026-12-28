//! Windows Credential Manager backend (`advapi32`) for `lico-creds` (`M34`).
//! Fails closed: if Windows Credential Manager is unavailable or denies access, nothing is written to
//! any plaintext file or environment variable. Secrets are zeroed before buffers are freed.
#![allow(non_snake_case)]

use crate::keyring::{wipe_secret, Entry, Error};
use std::collections::BTreeMap;
use std::ffi::c_void;

const CRED_TYPE_GENERIC: u32 = 1;
const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
const CRED_MAX_BLOB: usize = 2560; // Windows CRED_MAX_CREDENTIAL_BLOB_SIZE (5 * 512)
const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_NOT_FOUND: i32 = 1168;
const ERROR_NO_SUCH_LOGON_SESSION: i32 = 1312;
const RPC_S_SERVER_UNAVAILABLE: i32 = 1722;

#[repr(C)]
#[derive(Clone, Copy)]
struct FileTime {
    lo: u32,
    hi: u32,
}

#[repr(C)]
struct CredentialW {
    flags: u32,
    kind: u32,
    target_name: *mut u16,
    comment: *mut u16,
    last_written: FileTime,
    blob_size: u32,
    blob: *mut u8,
    persist: u32,
    attr_count: u32,
    attrs: *mut c_void,
    target_alias: *mut u16,
    user_name: *mut u16,
}

#[link(name = "advapi32")]
extern "system" {
    fn CredWriteW(cred: *const CredentialW, flags: u32) -> i32;
    fn CredReadW(target: *const u16, kind: u32, flags: u32, out: *mut *mut CredentialW) -> i32;
    fn CredEnumerateW(filter: *const u16, flags: u32, count: *mut u32, out: *mut *mut *mut CredentialW) -> i32;
    fn CredDeleteW(target: *const u16, kind: u32, flags: u32) -> i32;
    fn CredFree(buf: *mut c_void);
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe fn from_wide(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

fn filetime_to_unix(ft: FileTime) -> u64 {
    let ticks = ((ft.hi as u64) << 32) | (ft.lo as u64);
    (ticks / 10_000_000).saturating_sub(11_644_473_600)
}

fn os_err() -> Error {
    let err = std::io::Error::last_os_error();
    match err.raw_os_error() {
        Some(ERROR_NOT_FOUND) => Error::NotFound,
        Some(ERROR_ACCESS_DENIED) => Error::Locked,
        Some(ERROR_NO_SUCH_LOGON_SESSION | RPC_S_SERVER_UNAVAILABLE) => Error::NoService,
        Some(code) => Error::Failed(format!("Windows Credential Manager error {code}")),
        None => Error::Failed("Windows Credential Manager error".into()),
    }
}

fn target_of(pairs: &[(&str, &str)]) -> (String, String) {
    let get = |k: &str| pairs.iter().find(|(pk, _)| *pk == k).map(|(_, v)| *v);
    if get("application") == Some("lico") {
        if let Some(r) = get("ref") {
            return (format!("lico:{r}"), get("account").unwrap_or("lico").to_string());
        }
    }
    if let (Some(service), Some(user)) = (get("service"), get("username")) {
        return (format!("{user}@{service}"), user.to_string());
    }
    let mut sorted: Vec<(&str, &str)> = pairs.to_vec();
    sorted.sort_unstable();
    let key = sorted.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
    (format!("lico-attr:{key}"), "lico".to_string())
}

fn parse_service_user(target: &str, user: &str) -> Option<(String, String)> {
    if target.starts_with("lico:") || target.starts_with("lico-attr:") {
        return None;
    }
    if !user.is_empty() {
        if let Some(svc) = target.strip_prefix(user).and_then(|rest| rest.strip_prefix('@')) {
            if !svc.is_empty() {
                return Some((svc.to_string(), user.to_string()));
            }
        }
    }
    Some((target.to_string(), user.to_string()))
}

struct EnumGuard {
    ptr: *mut *mut CredentialW,
    count: usize,
}

impl EnumGuard {
    fn list(filter: Option<&str>) -> Result<Option<EnumGuard>, Error> {
        let filter_w = filter.map(wide);
        let (mut count, mut ptr) = (0u32, std::ptr::null_mut());
        let ok = unsafe { CredEnumerateW(filter_w.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()), 0, &mut count, &mut ptr) };
        if ok != 0 {
            return Ok(Some(EnumGuard { ptr, count: count as usize }));
        }
        match os_err() {
            Error::NotFound => Ok(None),
            other => Err(other),
        }
    }

    fn iter(&self) -> impl Iterator<Item = &CredentialW> {
        (0..self.count).filter_map(|i| unsafe { (*self.ptr.add(i)).as_ref() })
    }
}

impl Drop for EnumGuard {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { CredFree(self.ptr.cast()) };
        }
    }
}

pub struct Store;

impl Store {
    /// Verifies Windows Credential Manager is reachable for this logon session; fails closed otherwise.
    pub fn open() -> Result<Store, Error> {
        let _ = EnumGuard::list(Some("lico:*"))?;
        Ok(Store)
    }

    fn write_target(&self, target: &str, user: &str, label: &str, secret: &[u8]) -> Result<(), Error> {
        if secret.len() > CRED_MAX_BLOB {
            return Err(Error::Failed(format!("secret exceeds Windows Credential Manager limit ({CRED_MAX_BLOB} bytes)")));
        }
        let mut target_w = wide(target);
        let mut user_w = wide(user);
        let mut comment_w = wide(label);
        let mut blob = secret.to_vec();
        let cred = CredentialW {
            flags: 0,
            kind: CRED_TYPE_GENERIC,
            target_name: target_w.as_mut_ptr(),
            comment: comment_w.as_mut_ptr(),
            last_written: FileTime { lo: 0, hi: 0 },
            blob_size: blob.len() as u32,
            blob: if blob.is_empty() { std::ptr::null_mut() } else { blob.as_mut_ptr() },
            persist: CRED_PERSIST_LOCAL_MACHINE,
            attr_count: 0,
            attrs: std::ptr::null_mut(),
            target_alias: std::ptr::null_mut(),
            user_name: user_w.as_mut_ptr(),
        };
        let ok = unsafe { CredWriteW(&cred, 0) };
        wipe_secret(&mut blob);
        if ok != 0 { Ok(()) } else { Err(os_err()) }
    }

    pub fn set(&mut self, pairs: &[(&str, &str)], label: &str, secret: &[u8]) -> Result<(), Error> {
        let (target, user) = target_of(pairs);
        self.write_target(&target, &user, label, secret)
    }

    pub fn get(&mut self, pairs: &[(&str, &str)]) -> Result<Vec<u8>, Error> {
        let (target, _) = target_of(pairs);
        let target_w = wide(&target);
        let mut out: *mut CredentialW = std::ptr::null_mut();
        if unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut out) } == 0 || out.is_null() {
            return Err(os_err());
        }
        let secret = unsafe {
            let c = &*out;
            let bytes = if c.blob.is_null() || c.blob_size == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(c.blob, c.blob_size as usize).to_vec()
            };
            if !c.blob.is_null() && c.blob_size > 0 {
                for i in 0..c.blob_size as usize {
                    std::ptr::write_volatile(c.blob.add(i), 0);
                }
            }
            CredFree(out.cast());
            bytes
        };
        Ok(secret)
    }

    pub fn services(&mut self) -> Result<BTreeMap<String, usize>, Error> {
        let mut found = BTreeMap::new();
        let Some(guard) = EnumGuard::list(None)? else { return Ok(found) };
        for cred in guard.iter().filter(|c| c.kind == CRED_TYPE_GENERIC) {
            let (target, user) = unsafe { (from_wide(cred.target_name), from_wide(cred.user_name)) };
            if let Some((service, _)) = parse_service_user(&target, &user) {
                if crate::gate::valid_name(&service) {
                    *found.entry(service).or_insert(0) += 1;
                }
            }
        }
        Ok(found)
    }

    pub fn entries(&mut self, service: &str) -> Result<Vec<Entry>, Error> {
        let mut out = Vec::new();
        let Some(guard) = EnumGuard::list(None)? else { return Ok(out) };
        for cred in guard.iter().filter(|c| c.kind == CRED_TYPE_GENERIC) {
            let (target, user) = unsafe { (from_wide(cred.target_name), from_wide(cred.user_name)) };
            if let Some((svc, who)) = parse_service_user(&target, &user) {
                if svc == service && !who.is_empty() {
                    out.push(Entry { user: who, changed: filetime_to_unix(cred.last_written) });
                }
            }
        }
        out.sort_by(|a, b| a.user.cmp(&b.user));
        Ok(out)
    }

    pub fn put(&mut self, service: &str, user: &str, secret: &[u8]) -> Result<bool, Error> {
        let mut matched = Vec::new();
        if let Some(guard) = EnumGuard::list(None)? {
            for cred in guard.iter().filter(|c| c.kind == CRED_TYPE_GENERIC) {
                let (target, who) = unsafe { (from_wide(cred.target_name), from_wide(cred.user_name)) };
                if let Some((svc, u)) = parse_service_user(&target, &who) {
                    if svc == service && u == user {
                        matched.push(target);
                    }
                }
            }
        }
        match matched.as_slice() {
            [] => self.write_target(&format!("{user}@{service}"), user, &format!("Password for '{user}' on '{service}'"), secret).map(|()| true),
            [existing] => self.write_target(existing, user, &format!("Password for '{user}' on '{service}'"), secret).map(|()| false),
            _ => Err(Error::Failed("two entries have these names".into())),
        }
    }

    pub fn delete(&mut self, pairs: &[(&str, &str)]) -> Result<(), Error> {
        let (target, _) = target_of(pairs);
        let target_w = wide(&target);
        if unsafe { CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0 {
            Ok(())
        } else {
            Err(os_err())
        }
    }
}
