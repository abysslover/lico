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
fn the_home_of_a_process_is_what_two_names_of_its_environment_say_and_only_its_own_record_is_read_there() {
    let home = |environ: &[u8]| home_in(environ);
    assert_eq!(home(b"PATH=/bin\0HOME=/own/h\0CLAUDE_CONFIG_DIR=/own/profile\0A_KEY=never-kept\0"), Some(PathBuf::from("/own/profile")));
    assert_eq!(home(b"HOME=/own/h\0HOME=/own/second\0"), Some(PathBuf::from("/own/h/.claude")), "the first entry of a name counts");
    assert_eq!(home(b"XHOME=/own/x\0HOMEX=/own/y\0CLAUDE_CONFIG_DIRS=/own/z\0MY_HOME=/own/w\0HOME=/own/h"), Some(PathBuf::from("/own/h/.claude")), "names that only look alike; a last entry with no end");
    assert_eq!(home(b"CLAUDE_CONFIG_DIR=\0HOME=/own/h\0"), None, "a name that is there and names no folder is not passed over");
    assert_eq!(home(b"CLAUDE_CONFIG_DIR=profile\0HOME=/own/h\0"), None, "not an absolute path");
    assert_eq!(home(b"PATH=/bin\0"), None);
    assert_eq!(home(b""), None);
    let long = [b"HOME=/".as_slice(), &vec![b'a'; MAX_HOME_BYTES + 1]].concat();
    assert_eq!(home(&long), None, "too long for a path");
    let split = [b"FILL=".as_slice(), &vec![b'x'; 4096 - 8], b"\0HOME=/own/split\0"].concat();
    assert_eq!(home(&split), Some(PathBuf::from("/own/split/.claude")), "an entry that lies across two reads");

    let kept = std::env::temp_dir().join(format!("lico_held_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(kept.join("sessions")).unwrap();
    let here = "linux:m:pid:[1]";
    let record = |pid: u32, start: u32| format!(r#"{{"pid":{pid},"sessionId":"c{pid}","procStart":"{start}","pidDomain":"{here}"}}"#);
    std::fs::write(kept.join("sessions").join("21.json"), record(21, 210)).unwrap();
    std::fs::write(kept.join("sessions").join("22.json"), record(23, 230)).unwrap();
    assert_eq!(of_process(&kept, 21, 210, Some(here)), Some(Record { session: "c21".into(), pid: 21, at: At::Runs }));
    assert_eq!(of_process(&kept, 21, 211, Some(here)), None, "a process of the same number that started at another time");
    assert_eq!(of_process(&kept, 21, 210, Some("linux:other:pid:[1]")), None, "counted elsewhere");
    assert_eq!(of_process(&kept, 22, 230, Some(here)), None, "a file that is the record of another process");
    assert_eq!(of_process(&kept, 24, 240, Some(here)), None, "no record");
    std::fs::remove_dir_all(&kept).unwrap();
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
