//! The durable log of a session, read from the disk and not through the host.

use std::path::Path;

/// (sequence, payload) of every whole record, in the order of the files.
pub fn records(log: &Path, session: &str) -> Vec<(u64, Vec<u8>)> {
    let start = format!("{session}.");
    let mut files: Vec<_> = std::fs::read_dir(log).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.retain(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&start) && n.ends_with(".seg")));
    files.sort();
    let mut out = Vec::new();
    for file in files {
        let data = match std::fs::read(&file) {
            Ok(data) => data,
            Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => continue, // the host dropped its oldest file after the listing: as a reading a moment later
            Err(cause) => panic!("{}: {cause}", file.display()),
        };
        let mut rest = &data[..];
        while rest.len() >= 12 {
            let length = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
            let seq = u64::from_le_bytes(rest[4..12].try_into().unwrap());
            let Some(payload) = rest[12..].get(..length) else { break };
            out.push((seq, payload.to_vec()));
            rest = &rest[12 + length..];
        }
    }
    out
}

/// The records as text.
pub fn lines(log: &Path, session: &str) -> Vec<String> {
    records(log, session).into_iter().map(|(_, payload)| String::from_utf8_lossy(&payload).into_owned()).collect()
}

/// What the synthetic agent said back.
pub fn echoes(log: &Path, session: &str) -> Vec<String> {
    lines(log, session).into_iter().filter_map(|line| line.strip_prefix("echo ").map(str::to_string)).collect()
}

/// What the host's list of sessions on the disk says of one, when it is there.
pub fn registered(folder: &crate::Folder, session: &str) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(folder.join("registry/sessions.json")).ok()?;
    let all: serde_json::Value = serde_json::from_str(&text).ok()?;
    all["sessions"].as_array()?.iter().find(|s| s["session"] == session).cloned()
}
