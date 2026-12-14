//! `lico sandbox ...` CLI parser (`M29-P03`): a pure leaf that builds `sandbox.*` JSON requests
//! from command arguments and resolves relative `--src`/`--dest` paths against `cwd`.

use serde_json::{json, Value};
use std::path::Path;

fn abs_from(cwd: &Path, raw: &str) -> String {
    let p = Path::new(raw);
    if p.is_absolute() {
        raw.to_string()
    } else {
        cwd.join(p).to_string_lossy().into_owned()
    }
}

/// Builds the JSON request for `lico sandbox ARGS...`, reading prompt stdin via `read_stdin` when `--` or `-` is used.
pub fn request_with_stdin<F>(args: &[&str], cwd: &Path, mut read_stdin: F) -> Result<Value, &'static str>
where
    F: FnMut() -> String,
{
    match args {
        ["profiles"] => Ok(json!({"op": "sandbox.profiles"})),
        ["list", rest @ ..] => {
            let profile = parse_one_flag(rest, "--profile")?;
            Ok(json!({"op": "sandbox.list", "profile": profile}))
        }
        ["new", rest @ ..] => {
            let (mut profile, mut job, mut net, mut ssd) = (None, None, None, false);
            let mut it = rest.iter();
            while let Some(&tok) = it.next() {
                match tok {
                    "--profile" if profile.is_none() => profile = Some(*it.next().ok_or("usage")?),
                    "--job" if job.is_none() => job = Some(*it.next().ok_or("usage")?),
                    "--net" if net.is_none() => net = Some(*it.next().ok_or("usage")?),
                    "--ssd" => ssd = true,
                    _ => return Err("usage"),
                }
            }
            let mut r = json!({"op": "sandbox.new", "profile": profile.ok_or("usage")?, "job": job.ok_or("usage")?});
            if let Some(n) = net {
                r["net"] = json!(n);
            }
            if ssd {
                r["ssd"] = json!(true);
            }
            Ok(r)
        }
        ["put" | "push", rest @ ..] => {
            let (mut profile, mut job, mut src) = (None, None, None);
            let mut it = rest.iter();
            while let Some(&tok) = it.next() {
                match tok {
                    "--profile" if profile.is_none() => profile = Some(*it.next().ok_or("usage")?),
                    "--job" if job.is_none() => job = Some(*it.next().ok_or("usage")?),
                    "--src" if src.is_none() => src = Some(*it.next().ok_or("usage")?),
                    _ => return Err("usage"),
                }
            }
            Ok(json!({
                "op": "sandbox.put",
                "profile": profile.ok_or("usage")?,
                "job": job.ok_or("usage")?,
                "src": abs_from(cwd, src.ok_or("usage")?),
            }))
        }
        ["run", rest @ ..] => {
            let (mut profile, mut job, mut net, mut timeout_secs, mut thinking, mut prompt) = (None, None, None, None, false, None);
            let mut it = rest.iter();
            while let Some(&tok) = it.next() {
                match tok {
                    "--profile" if profile.is_none() => profile = Some(*it.next().ok_or("usage")?),
                    "--job" if job.is_none() => job = Some(*it.next().ok_or("usage")?),
                    "--net" if net.is_none() => net = Some(*it.next().ok_or("usage")?),
                    "--timeout" if timeout_secs.is_none() => {
                        let parsed = it.next().ok_or("usage")?.parse::<u64>().map_err(|_| "usage")?;
                        timeout_secs = Some(parsed);
                    }
                    "--thinking" => thinking = true,
                    other if prompt.is_none() && (!other.starts_with('-') || other == "-") => {
                        prompt = Some(if other == "-" { read_stdin() } else { other.to_string() });
                    }
                    _ => return Err("usage"),
                }
            }
            let mut r = json!({
                "op": "sandbox.run",
                "profile": profile.ok_or("usage")?,
                "job": job.ok_or("usage")?,
                "prompt": prompt.ok_or("usage")?,
            });
            if let Some(n) = net {
                r["net"] = json!(n);
            }
            if let Some(t) = timeout_secs {
                r["timeout_secs"] = json!(t);
            }
            if thinking {
                r["thinking"] = json!(true);
            }
            Ok(r)
        }
        ["inspect", rest @ ..] => {
            let (profile, job) = parse_two_flags(rest, "--profile", "--job")?;
            Ok(json!({"op": "sandbox.inspect", "profile": profile, "job": job}))
        }
        ["pull", rest @ ..] => {
            let (mut profile, mut job, mut dest, mut file, mut force) = (None, None, None, None, false);
            let mut it = rest.iter();
            while let Some(&tok) = it.next() {
                match tok {
                    "--profile" if profile.is_none() => profile = Some(*it.next().ok_or("usage")?),
                    "--job" if job.is_none() => job = Some(*it.next().ok_or("usage")?),
                    "--dest" if dest.is_none() => dest = Some(*it.next().ok_or("usage")?),
                    "--file" if file.is_none() => file = Some(*it.next().ok_or("usage")?),
                    "--force" => force = true,
                    _ => return Err("usage"),
                }
            }
            let mut r = json!({
                "op": "sandbox.pull",
                "profile": profile.ok_or("usage")?,
                "job": job.ok_or("usage")?,
                "dest": abs_from(cwd, dest.ok_or("usage")?),
            });
            if let Some(f) = file {
                r["file"] = json!(f);
            }
            if force {
                r["force"] = json!(true);
            }
            Ok(r)
        }
        ["clean", rest @ ..] => {
            let (mut profile, mut job, mut all) = (None, None, false);
            let mut it = rest.iter();
            while let Some(&tok) = it.next() {
                match tok {
                    "--profile" if profile.is_none() => profile = Some(*it.next().ok_or("usage")?),
                    "--job" if job.is_none() => job = Some(*it.next().ok_or("usage")?),
                    "--all" => all = true,
                    _ => return Err("usage"),
                }
            }
            let mut r = json!({"op": "sandbox.clean", "profile": profile.ok_or("usage")?, "job": job.ok_or("usage")?});
            if all {
                r["all"] = json!(true);
            }
            Ok(r)
        }
        ["tui-cmd", rest @ ..] => {
            let (mut profile, mut job, mut mode, mut net) = (None, None, None, None);
            let mut it = rest.iter();
            while let Some(&tok) = it.next() {
                match tok {
                    "--profile" if profile.is_none() => profile = Some(*it.next().ok_or("usage")?),
                    "--job" if job.is_none() => job = Some(*it.next().ok_or("usage")?),
                    "--mode" if mode.is_none() => mode = Some(*it.next().ok_or("usage")?),
                    "--net" if net.is_none() => net = Some(*it.next().ok_or("usage")?),
                    _ => return Err("usage"),
                }
            }
            let mut r = json!({"op": "sandbox.tui_cmd", "profile": profile.ok_or("usage")?, "job": job.ok_or("usage")?});
            if let Some(m) = mode {
                r["mode"] = json!(m);
            }
            if let Some(n) = net {
                r["net"] = json!(n);
            }
            Ok(r)
        }
        _ => Err("usage"),
    }
}

fn parse_one_flag<'a>(rest: &[&'a str], flag_name: &str) -> Result<&'a str, &'static str> {
    if rest.len() == 2 && rest[0] == flag_name {
        Ok(rest[1])
    } else {
        Err("usage")
    }
}

fn parse_two_flags<'a>(rest: &[&'a str], flag_a: &str, flag_b: &str) -> Result<(&'a str, &'a str), &'static str> {
    let (mut a, mut b) = (None, None);
    let mut it = rest.iter();
    while let Some(&tok) = it.next() {
        if tok == flag_a && a.is_none() {
            a = Some(*it.next().ok_or("usage")?);
        } else if tok == flag_b && b.is_none() {
            b = Some(*it.next().ok_or("usage")?);
        } else {
            return Err("usage");
        }
    }
    Ok((a.ok_or("usage")?, b.ok_or("usage")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;

    fn map(v: &Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn cli_subcommands_build_valid_sandbox_requests() {
        let cwd = Path::new("/work/here");
        for (args, want) in [
            (vec!["profiles"], json!({"op": "sandbox.profiles"})),
            (vec!["list", "--profile", "p1"], json!({"op": "sandbox.list", "profile": "p1"})),
            (vec!["new", "--profile", "p1", "--job", "j1", "--net", "off", "--ssd"], json!({"op": "sandbox.new", "profile": "p1", "job": "j1", "net": "off", "ssd": true})),
            (vec!["put", "--profile", "p1", "--job", "j1", "--src", "a.txt"], json!({"op": "sandbox.put", "profile": "p1", "job": "j1", "src": "/work/here/a.txt"})),
            (vec!["run", "--profile", "p1", "--job", "j1", "--timeout", "15", "--thinking", "solve it"], json!({"op": "sandbox.run", "profile": "p1", "job": "j1", "timeout_secs": 15, "thinking": true, "prompt": "solve it"})),
            (vec!["run", "--profile", "p1", "--job", "j1", "-"], json!({"op": "sandbox.run", "profile": "p1", "job": "j1", "prompt": "from-stdin"})),
            (vec!["inspect", "--profile", "p1", "--job", "j1"], json!({"op": "sandbox.inspect", "profile": "p1", "job": "j1"})),
            (vec!["pull", "--profile", "p1", "--job", "j1", "--dest", "out", "--file", "SUMMARY.md", "--force"], json!({"op": "sandbox.pull", "profile": "p1", "job": "j1", "dest": "/work/here/out", "file": "SUMMARY.md", "force": true})),
            (vec!["clean", "--profile", "p1", "--job", "j1", "--all"], json!({"op": "sandbox.clean", "profile": "p1", "job": "j1", "all": true})),
            (vec!["tui-cmd", "--profile", "p1", "--job", "j1", "--mode", "shell", "--net", "allowlist"], json!({"op": "sandbox.tui_cmd", "profile": "p1", "job": "j1", "mode": "shell", "net": "allowlist"})),
        ] {
            let got = request_with_stdin(&args, cwd, || "from-stdin".to_string()).unwrap();
            assert_eq!(got, want, "{args:?}");
            assert!(crate::sandbox_ops::valid(got["op"].as_str().unwrap(), &map(&got)), "{args:?}");
        }
        assert!(request_with_stdin(&[], cwd, String::new).is_err());
        assert!(request_with_stdin(&["list"], cwd, String::new).is_err());
        assert!(request_with_stdin(&["run", "--profile", "p1", "--job", "j1", "--bogus", "hi"], cwd, String::new).is_err());
    }
}
