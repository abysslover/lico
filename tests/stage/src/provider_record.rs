//! The record of a program that Lico runs (`src/host/adapters/<program>/capabilities.json`): the version it was looked at in, what that version offers and what Lico does with each part. For Codex the
//! schema of its protocol, as that version generated it, is kept beside the tests.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{repo, schema};

const FILES: [&str; 4] = ["ClientRequest.json", "ServerRequest.json", "ServerNotification.json", "ClientNotification.json"];
const DECISIONS: [&str; 2] = ["mapped_to_host_approval", "answered_with_error"];

#[track_caller]
pub fn json_of(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap_or_else(|cause| panic!("{}: {cause}", path.display()))).unwrap()
}

#[track_caller]
pub fn record_of(program: &str) -> Value {
    json_of(&repo().join("src/host/adapters").join(program).join("capabilities.json"))
}

pub fn recorded_schema() -> PathBuf {
    repo().join("tests/fixtures/codex_app_server/schema")
}

fn names(option: &Value) -> Vec<String> {
    let method = &option["properties"]["method"];
    method["enum"].as_array().into_iter().flatten().chain(method.get("const")).filter_map(Value::as_str).map(str::to_string).collect()
}

/// What a schema offers: the methods of each kind, in order, and the hash of each file.
pub struct Offered {
    pub client_requests: Vec<String>,
    pub server_requests: Vec<String>,
    pub notifications: Vec<String>,
    pub hashes: Value,
}

impl Offered {
    #[track_caller]
    pub fn of(folder: &Path) -> Offered {
        Offered::read(folder).unwrap_or_else(|why| panic!("{}: {why}", folder.display()))
    }

    /// The same for a schema that may not be whole.
    pub fn read(folder: &Path) -> Result<Offered, String> {
        let methods = |name: &str| {
            let text = std::fs::read(folder.join(name)).map_err(|cause| format!("the schema has no {name}: {cause}"))?;
            let file: Value = serde_json::from_slice(&text).map_err(|cause| format!("{name} of the schema: {cause}"))?;
            let mut all: Vec<String> = file["oneOf"].as_array().ok_or_else(|| format!("{name} of the schema lists no messages"))?.iter().flat_map(names).collect();
            all.sort();
            Ok::<_, String>(all)
        };
        let hash = |name: &str| {
            let said = Command::new("sha256sum").arg(folder.join(name)).output().unwrap();
            assert!(said.status.success(), "{}", String::from_utf8_lossy(&said.stderr));
            Value::from(String::from_utf8(said.stdout).unwrap().split_whitespace().next().unwrap())
        };
        methods(FILES[3])?;
        Ok(Offered {
            client_requests: methods(FILES[0])?,
            server_requests: methods(FILES[1])?,
            notifications: methods(FILES[2])?,
            hashes: FILES.iter().map(|name| (name.to_string(), hash(name))).collect::<serde_json::Map<_, _>>().into(),
        })
    }
}

/// Why the record of Codex cannot be trusted for the program of version `installed` that offers this. Empty: it can.
pub fn problems(record: &Value, installed: &str, offered: &Offered) -> Vec<String> {
    let mut found = Vec::new();
    let version = &record["version"];
    match version["cli"].as_str() {
        Some(cli) if version["pinned"] == true => {
            if cli != installed {
                found.push(format!("installed version {installed} is not the pinned {cli}"));
            }
        }
        _ => found.push("the version is not pinned".into()),
    }
    if record["protocol_schema"]["sha256"] != offered.hashes {
        found.push("the program's protocol schema differs from the recorded one".into());
    }
    for method in &offered.server_requests {
        if !record["server_requests"][method]["decision"].as_str().is_some_and(|made| DECISIONS.contains(&made)) {
            found.push(format!("server request {method} has no handling decision"));
        }
    }
    for (kind, known) in [("client_requests", &offered.client_requests), ("notifications", &offered.notifications)] {
        for method in record[kind]["mapped"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|method| !known.iter().any(|k| k == method)) {
            found.push(format!("mapped {kind} {method} is not in the schema"));
        }
    }
    if record["unverified"].as_array().is_none_or(Vec::is_empty) {
        found.push("nothing is marked unverified".into());
    }
    for item in record["unsupported"].as_array().into_iter().flatten().filter(|item| item["reason"].as_str().is_none_or(str::is_empty)) {
        found.push(format!("unsupported entry {item} has no reason"));
    }
    found
}

/// What the schema in `folder` says against a message of the server. Empty: it is one of its messages.
#[track_caller]
pub fn message_errors(folder: &Path, message: &Value) -> Vec<String> {
    let file = if message.get("id").is_some() { FILES[1] } else { FILES[2] };
    let (root, method) = (json_of(&folder.join(file)), message["method"].as_str().unwrap());
    let option = root["oneOf"].as_array().unwrap().iter().find(|option| names(option).iter().any(|name| name == method));
    let none = Value::Object(Default::default());
    option.map_or_else(|| vec![format!("{method}: not in {file}")], |option| schema::errors(message.get("params").unwrap_or(&none), &option["properties"]["params"], &root, method))
}
