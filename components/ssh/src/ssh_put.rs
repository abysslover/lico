//! Copies files to the computer a session works on (M29-P15): the person drops a file onto a chat whose program runs over SSH, and the program can only open what is there.
//!
//! One connection carries them all: the names and sizes go as an argument, the bytes one file after the other on standard input. The other side makes ONE folder of its own for
//! them (`mkdtemp`: a name nobody can guess, open to its owner only) under the temporary folder of that computer, and answers with the paths once every byte is there; a copy
//! that stops half way takes its folder away again and gives no path. Folders of earlier copies are taken away after `KEPT_DAYS`, when the next copy is made.

use std::fs::File;
use std::io::{Read, Write};

use lico_core::core::Shared;
use lico_util::shape::{refused_char, valid_path_shape};
use serde_json::{json, Value};

use crate::ssh_remote::{run_ssh_fed, shell_quote};

pub const PUT_MAX_FILES: usize = 32;
/// The most bytes of one copy, all files together.
pub const PUT_MAX_BYTES: u64 = 256 * 1024 * 1024;
/// The whole copy, from the connection to the answer.
pub const PUT_TIMEOUT_SECS: u64 = 120;
const KEPT_DAYS: u32 = 7;
const ANSWER_MAX: usize = 64 * 1024;

/// A file to copy: the name it keeps there, the opened file and the number of bytes it has.
pub struct Outgoing {
    pub name: String,
    pub file: File,
    pub size: u64,
}

const RECEIVER: &str = r#"
import errno, json, os, shutil, stat, sys, tempfile, time
MARK = 'lico-files-'
base = tempfile.gettempdir()
old = time.time() - int(sys.argv[2]) * 86400
for name in os.listdir(base):
    if name.startswith(MARK):
        path = os.path.join(base, name)
        try:
            seen = os.lstat(path)
        except OSError:
            continue
        if stat.S_ISDIR(seen.st_mode) and seen.st_uid == os.geteuid() and seen.st_mtime < old:
            shutil.rmtree(path, ignore_errors=True)
made = tempfile.mkdtemp(prefix=MARK)
try:
    paths = []
    for name, left in json.loads(sys.argv[1]):
        path = os.path.join(made, name)
        with open(path, 'xb') as out:
            while left:
                part = sys.stdin.buffer.read(min(left, 1 << 20))
                if not part:
                    raise EOFError
                out.write(part)
                left -= len(part)
        paths.append(path)
    print('LICO_OK=' + json.dumps(paths), flush=True)
except BaseException as e:
    shutil.rmtree(made, ignore_errors=True)
    print('LICO_ERR=' + ('remote_full' if getattr(e, 'errno', None) in (errno.ENOSPC, errno.EDQUOT) else 'remote_failed'))
"#;

/// Copies the files and gives their paths on `host`, in the same order.
pub fn put_files(shared: &Shared, host: &str, files: Vec<Outgoing>) -> Result<Vec<String>, &'static str> {
    put_files_within(shared, host, files, PUT_TIMEOUT_SECS)
}

pub fn put_files_within(shared: &Shared, host: &str, files: Vec<Outgoing>, timeout_secs: u64) -> Result<Vec<String>, &'static str> {
    let plain = |name: &str| !name.is_empty() && name != "." && name != ".." && name.len() <= 250 && !name.contains('/') && !name.chars().any(refused_char);
    if files.is_empty() || files.len() > PUT_MAX_FILES || !files.iter().all(|f| plain(&f.name)) {
        return Err("bad_request");
    }
    if files.iter().fold(0u64, |sum, f| sum.saturating_add(f.size)) > PUT_MAX_BYTES {
        return Err("too_large");
    }
    let mut list: Vec<(String, u64)> = Vec::with_capacity(files.len());
    for f in &files {
        let name = (1..).map(|n| if n == 1 { f.name.clone() } else { format!("{n}-{}", f.name) }).find(|name| list.iter().all(|(taken, _)| taken != name));
        list.push((name.unwrap_or_default(), f.size));
    }
    let count = files.len();
    let inner = format!(
        "umask 077; command -v python3 >/dev/null 2>&1 || {{ echo LICO_ERR=remote_python_missing; exit 0; }}; exec python3 -I -c {} {} {KEPT_DAYS}",
        shell_quote(RECEIVER),
        shell_quote(&json!(list).to_string())
    );
    let feed = move |mut pipe: std::process::ChildStdin| {
        for mut f in files {
            match std::io::copy(&mut (&mut f.file).take(f.size), &mut pipe) {
                Ok(n) if n == f.size => {}
                _ => return, // the other side ended or the file got shorter: the pipe closes early and the copy is given up there
            }
        }
        let _ = pipe.flush();
    };
    let (_, said) = run_ssh_fed(shared, host, &inner, Some(Box::new(feed)), ANSWER_MAX, timeout_secs)?;
    for line in said.lines() {
        if let Some(code) = line.strip_prefix("LICO_ERR=") {
            return Err(match code.trim() {
                "remote_python_missing" => "remote_python_missing",
                "remote_full" => "remote_full",
                _ => "remote_failed",
            });
        }
        if let Some(list) = line.strip_prefix("LICO_OK=") {
            let paths: Vec<String> = serde_json::from_str::<Value>(list).ok().and_then(|v| Some(v.as_array()?.iter().filter_map(|p| p.as_str().map(str::to_string)).collect())).unwrap_or_default();
            if paths.len() == count && paths.iter().all(|p| p.starts_with('/') && valid_path_shape(p)) {
                return Ok(paths);
            }
        }
    }
    Err("remote_failed")
}

#[cfg(test)]
#[path = "ssh_put_tests.rs"]
mod tests;
