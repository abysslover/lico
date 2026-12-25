//! What tells, besides the process list, whether a program can be the writer of a chat (`M31-P02`). Read for `live.rs`:
//! - Claude Code's own record of each of its processes, `<home>/sessions/<pid>.json`: the conversation the process holds now (`sessionId`), its number and its start (`pid`,
//!   `procStart`: the start time of its stat line), and where that number counts (`pidDomain`: the machine and its pid namespace). Measured with Claude Code 2.1.358 in a home of
//!   its own: the record follows `/clear` and `/resume` in the same process, a headless run writes one too, the program removes it when it ends, and it stays when the program is
//!   killed. So a record says something only together with the process list: its process runs here (the same number with the same start), has ended, or is counted elsewhere
//!   (another machine or namespace that shares the home), and that last one can be neither confirmed nor ruled out. Only the records of the chat's own home are read: a program
//!   whose home is another one (it may share the `projects` folder by a link) keeps its record there, and nothing this module reads says which home a process uses. The key
//!   files beside the records are never opened.
//! - whether a transcript is kept on a disk of this machine (`/proc/self/mountinfo`): the writer of a file of a network file system may run on another machine.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::Value;

use super::open_regular_nofollow;

/// Where the process of a record stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum At {
    Runs,      // on this machine, the very process of the record
    Ended,     // counted here, and no such process any more: a record left behind
    Elsewhere, // counted on another machine or in another pid namespace, or the record does not say
}

/// One record of a Claude home, read against the processes of this machine.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Record {
    pub session: String,
    pub pid: u32, // 0 when the record is counted elsewhere
    pub at: At,
}

const MAX_RECORD_BYTES: u64 = 64 * 1024;
const MAX_RECORDS: usize = 512;

/// Where the pid numbers of this process count, written as Claude Code writes it.
pub(super) fn domain() -> Option<&'static str> {
    static DOMAIN: OnceLock<Option<String>> = OnceLock::new();
    DOMAIN
        .get_or_init(|| {
            let machine = std::fs::read_to_string("/etc/machine-id").ok()?;
            let space = std::fs::read_link("/proc/self/ns/pid").ok()?;
            Some(format!("linux:{}:{}", machine.trim(), space.to_string_lossy()))
        })
        .as_deref()
}

/// The conversation a record names and, when it is counted in `domain`, the number and the start of its process. `None`: not a record that can be read.
pub(super) fn parse(text: &str, domain: Option<&str>) -> Option<(String, Option<(u32, u64)>)> {
    let record: Value = serde_json::from_str(text).ok()?;
    let session = record.get("sessionId")?.as_str().filter(|s| !s.is_empty())?.to_string();
    let here = domain.is_some() && record.get("pidDomain").and_then(Value::as_str) == domain;
    let pid = record.get("pid").and_then(Value::as_u64).and_then(|p| u32::try_from(p).ok()).filter(|p| *p > 1);
    let start = match record.get("procStart") {
        Some(Value::String(s)) => s.parse::<u64>().ok(),
        Some(other) => other.as_u64(),
        None => None,
    };
    Some((session, if here { pid.zip(start) } else { None }))
}

/// Where the records of the home that keeps the Claude transcript `file` are (`<home>/projects/<folder>/<session>.jsonl`).
pub(super) fn sessions_dir(provider: &str, file: &Path) -> Option<PathBuf> {
    let projects = file.parent()?.parent().filter(|_| provider == "claude")?;
    (projects.file_name()? == "projects").then(|| projects.with_file_name("sessions"))
}

/// The records of `dir` (never one of a process `ours` says is this host's own), and whether all of them could be read: a home that has no such folder has none, and that is
/// all of them. `domain`: where the pid numbers of this host count; `start_of`: the start of the running process of that number, as its stat line has it.
pub(super) fn read(dir: &Path, domain: Option<&str>, start_of: &dyn Fn(u32) -> Option<u64>, ours: &dyn Fn(u32) -> bool) -> (Vec<Record>, bool) {
    let listing = match std::fs::read_dir(dir) {
        Ok(listing) => listing,
        Err(error) => return (Vec::new(), error.kind() == std::io::ErrorKind::NotFound),
    };
    let (mut records, mut whole) = (Vec::new(), true);
    for (seen, entry) in listing.enumerate() {
        let Ok(entry) = entry else { return (records, false) };
        if seen >= MAX_RECORDS {
            return (records, false);
        }
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue; // the key of a record is never opened
        }
        let mut text = String::new();
        let read = open_regular_nofollow(&path).is_some_and(|(file, _, _)| file.take(MAX_RECORD_BYTES).read_to_string(&mut text).is_ok());
        match read.then(|| parse(&text, domain)).flatten() {
            Some((session, Some((pid, start)))) if start_of(pid) == Some(start) => {
                if !ours(pid) {
                    records.push(Record { session, pid, at: At::Runs });
                }
            }
            Some((session, Some((pid, _)))) => records.push(Record { session, pid, at: At::Ended }),
            Some((session, None)) => records.push(Record { session, pid: 0, at: At::Elsewhere }),
            None => whole &= path.symlink_metadata().is_err(), // gone since it was listed: its program has ended; anything else is a record that could not be read
        }
    }
    (records, whole)
}

/// Whether the file system type `kind` of a mount keeps its files on another machine, or may (every `fuse.*` is taken so).
fn far(kind: &str) -> bool {
    kind.starts_with("nfs") || kind.starts_with("smb") || kind.starts_with("fuse.") || matches!(kind, "cifs" | "9p" | "ceph" | "lustre" | "afs" | "beegfs" | "gpfs" | "glusterfs" | "virtiofs" | "vboxsf" | "ncpfs" | "ocfs2" | "gfs2")
}

/// A mount point as `mountinfo` writes it, with its `\040` escapes read back.
fn unescaped(raw: &str) -> String {
    let (mut out, bytes, mut at) = (Vec::new(), raw.as_bytes(), 0);
    while at < bytes.len() {
        let code = (bytes[at] == b'\\').then(|| raw.get(at + 1..at + 4).and_then(|d| u8::from_str_radix(d, 8).ok())).flatten();
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 4 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether `path` (absolute, links resolved) lies on a disk of this machine by the mount table `mounts`: the deepest mount that holds it decides, and none means it is not known.
pub(super) fn on_a_disk_here(path: &str, mounts: &str) -> bool {
    let mut deepest: Option<(usize, bool)> = None;
    for line in mounts.lines() {
        let Some((head, tail)) = line.split_once(" - ") else { continue };
        let (Some(point), Some(kind)) = (head.split(' ').nth(4).map(unescaped), tail.split(' ').next()) else { continue };
        let holds = point == "/" || path == point || path.strip_prefix(point.as_str()).is_some_and(|rest| rest.starts_with('/'));
        if holds && deepest.map_or(true, |(len, _)| point.len() >= len) {
            deepest = Some((point.len(), !far(kind))); // of two mounts on one point the later line is the one on top
        }
    }
    deepest.is_some_and(|(_, near)| near)
}

/// Whether the transcript `file` is kept on a disk of this machine; what cannot be found out is not.
pub(super) fn kept_here(file: &Path) -> bool {
    let (Ok(real), Ok(mounts)) = (std::fs::canonicalize(file), std::fs::read_to_string("/proc/self/mountinfo")) else { return false };
    on_a_disk_here(&real.to_string_lossy(), &mounts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_names_its_conversation_and_its_process_only_when_it_is_counted_here() {
        let text = r#"{"pid":4242,"sessionId":"c1","procStart":"777","pidDomain":"linux:m:pid:[1]","status":"idle"}"#;
        assert_eq!(parse(text, Some("linux:m:pid:[1]")), Some(("c1".into(), Some((4242, 777)))));
        assert_eq!(parse(text, Some("linux:other:pid:[1]")), Some(("c1".into(), None)), "counted on another machine");
        assert_eq!(parse(text, None), Some(("c1".into(), None)), "this machine's own domain is not known");
        assert_eq!(parse(r#"{"pid":4242,"sessionId":"c1","pidDomain":"linux:m:pid:[1]"}"#, Some("linux:m:pid:[1]")), Some(("c1".into(), None)), "no start: not a process that can be found");
        assert_eq!(parse(r#"{"pid":4242,"procStart":"777"}"#, Some("linux:m:pid:[1]")), None, "no conversation");
        assert_eq!(parse("{\"pid\":42", Some("linux:m:pid:[1]")), None, "half a record");
    }

    #[test]
    fn the_records_of_a_home_are_read_against_the_processes_and_a_record_that_cannot_be_read_is_told() {
        let home = std::env::temp_dir().join(format!("lico_held_{}", lico_util::random::random_hex(6)));
        let dir = home.join("sessions");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(sessions_dir("claude", &home.join("projects").join("p").join("c1.jsonl")), Some(dir.clone()));
        assert_eq!(sessions_dir("codex", &home.join("projects").join("p").join("c1.jsonl")), None);
        assert_eq!(sessions_dir("claude", &home.join("elsewhere").join("p").join("c1.jsonl")), None);
        let here = "linux:m:pid:[1]";
        let record = |pid: u32, session: &str, domain: &str| format!(r#"{{"pid":{pid},"sessionId":"{session}","procStart":"{}","pidDomain":"{domain}"}}"#, pid * 10);
        std::fs::write(dir.join("11.json"), record(11, "runs", here)).unwrap();
        std::fs::write(dir.join("12.json"), record(12, "ended", here)).unwrap();
        std::fs::write(dir.join("13.json"), record(13, "ours", here)).unwrap();
        std::fs::write(dir.join("14.json"), record(14, "far", "linux:another:pid:[9]")).unwrap();
        std::fs::write(dir.join("11.abc.key"), "never opened").unwrap();
        let start_of = |pid: u32| (pid != 12).then_some(u64::from(pid) * 10);
        let (mut records, whole) = read(&dir, Some(here), &start_of, &|pid| pid == 13);
        records.sort_by(|a, b| a.session.cmp(&b.session));
        assert!(whole);
        assert_eq!(records, [Record { session: "ended".into(), pid: 12, at: At::Ended }, Record { session: "far".into(), pid: 0, at: At::Elsewhere }, Record { session: "runs".into(), pid: 11, at: At::Runs }]);
        std::fs::write(dir.join("15.json"), "{\"pid\":15").unwrap();
        assert!(!read(&dir, Some(here), &start_of, &|_| false).1, "half a record: not all of them were read");
        assert_eq!(read(&home.join("none"), Some(here), &start_of, &|_| false), (Vec::new(), true), "a home without the folder has no record");
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_file_is_on_a_disk_here_by_the_deepest_mount_that_holds_it() {
        let mounts = "24 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw\n\
                      90 24 0:50 / /net/far rw - nfs4 server:/export rw\n\
                      91 24 0:51 / /net/far\\040two rw - fuse.sshfs user@host: rw\n\
                      92 90 8:3 / /net/far/disk rw - xfs /dev/sdb1 rw\n";
        assert!(on_a_disk_here("/own/.claude/projects/x/c1.jsonl", mounts));
        assert!(!on_a_disk_here("/net/far/kept/c1.jsonl", mounts));
        assert!(!on_a_disk_here("/net/far two/c1.jsonl", mounts), "an escaped space in the mount point");
        assert!(on_a_disk_here("/net/far/disk/c1.jsonl", mounts), "a disk mounted below the far one");
        assert!(on_a_disk_here("/net/farther/c1.jsonl", mounts), "a name that only begins the same");
        assert!(!on_a_disk_here("/own/c1.jsonl", ""), "no mount holds it: not known");
    }
}
