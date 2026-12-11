//! SSH chat scanning and `.jsonl` transcript seeding for resumed `claude` and `codex`
//! sessions (`M07-P03`), and the tail of a conversation of `agy` from the program's own store (`M25-P26`).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use lico_text::{clip, sanitize};
use crate::core::Shared;
use crate::folders::derive_auto_title;
use lico_util::shape::valid_path_shape;
use lico_util::shape::valid_provider_session;
use crate::session::Session;
use crate::ssh::valid_ssh_host;
use crate::ssh_remote::{map_remote_err_pub, run_ssh_bounded, shell_quote, REMOTE_OP_TIMEOUT_SECS};

use super::{
    claude_msg_text, clean_title, codex_msg_text, is_codex_system_text, norm_path,
    open_regular_nofollow, real_dir, unbound_codex_home, ChatItem, MAX_LINES_PER_TURN,
    MAX_SCAN_FILES, MAX_SEED_BYTES, MAX_SEED_TURNS,
};

/// The most steps of a store that are looked at for the tail (most of them are tools, which say nothing here).
const AGY_SEED_ROWS: usize = 20_000;

pub(super) fn scan_ssh_chats(
    shared: &Shared,
    host: &str,
    raw_cwd: Option<&str>,
    remote_accounts: &[(String, String, String)],
) -> Result<(Option<String>, Vec<ChatItem>), &'static str> {
    if !valid_ssh_host(host) {
        return Err("bad_request");
    }
    if let Some(c) = raw_cwd {
        if !valid_path_shape(c) {
            return Err("bad_request");
        }
        if c != "~" && !c.starts_with("~/") && !c.starts_with('/') {
            return Err("folder_not_absolute");
        }
    }
    let accts_json = serde_json::to_string(
        &remote_accounts
            .iter()
            .map(|(id, prov, lbl)| json!([id, prov, lbl]))
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".into());
    let cwd_arg = raw_cwd.unwrap_or("");
    let py = concat!(
        "import json, os, stat, sys\n",
        "raw_cwd, accts = sys.argv[1], json.loads(sys.argv[2])\n",
        "home = os.path.expanduser('~')\n",
        "state_root = os.path.realpath(os.path.join(home, '.local', 'state', 'lico'))\n",
        "ws_root = os.path.join(state_root, 'workspaces')\n",
        "canon_cwd = None\n",
        "if raw_cwd:\n",
        "    exp = os.path.expanduser(raw_cwd) if (raw_cwd == '~' or raw_cwd.startswith('~/')) else raw_cwd\n",
        "    if not os.path.lexists(exp) and not os.path.exists(exp):\n",
        "        print('LICO_ERR=folder_missing'); sys.exit(0)\n",
        "    canon_cwd = os.path.realpath(exp)\n",
        "    if not os.path.exists(canon_cwd): print('LICO_ERR=folder_missing'); sys.exit(0)\n",
        "    if not os.path.isdir(canon_cwd): print('LICO_ERR=folder_not_directory'); sys.exit(0)\n",
        "    if canon_cwd == state_root or canon_cwd.startswith(state_root + '/'):\n",
        "        print('LICO_ERR=folder_protected'); sys.exit(0)\n",
        "    try: os.listdir(canon_cwd)\n",
        "    except OSError: print('LICO_ERR=folder_unreadable'); sys.exit(0)\n",
        "def match_dir(c):\n",
        "    if not c or not c.startswith('/'): return False\n",
        "    nc = c.rstrip('/') or '/'\n",
        "    if canon_cwd is not None: return nc == (canon_cwd.rstrip('/') or '/')\n",
        "    return nc == ws_root or nc.startswith(ws_root + '/')\n",
        "flags = os.O_RDONLY | getattr(os, 'O_NOFOLLOW', 0) | getattr(os, 'O_NONBLOCK', 0)\n",
        "def open_reg(p):\n",
        "    try:\n",
        "        st = os.lstat(p)\n",
        "        if stat.S_ISLNK(st.st_mode) or not stat.S_ISREG(st.st_mode): return None\n",
        "        fd = os.open(p, flags)\n",
        "        fst = os.fstat(fd)\n",
        "        if not stat.S_ISREG(fst.st_mode): os.close(fd); return None\n",
        "        buf = os.read(fd, 65536); os.close(fd)\n",
        "        return buf.decode('utf-8', 'replace'), int(fst.st_mtime)\n",
        "    except OSError: return None\n",
        "items = []\n",
        "for aid, prov, lbl in accts:\n",
        "    base = os.path.join(state_root, 'accounts', aid, prov)\n",
        "    if prov == 'claude':\n",
        "        proj = os.path.join(base, 'projects')\n",
        "        if not os.path.isdir(proj) or os.path.islink(proj): continue\n",
        "        for d in os.listdir(proj)[:500]:\n",
        "            dp = os.path.join(proj, d)\n",
        "            if not os.path.isdir(dp) or os.path.islink(dp): continue\n",
        "            for fn in os.listdir(dp)[:500]:\n",
        "                if not fn.endswith('.jsonl'): continue\n",
        "                sid = fn[:-6]\n",
        "                got = open_reg(os.path.join(dp, fn))\n",
        "                if not got: continue\n",
        "                txt, mt = got; fc, fp = None, ''\n",
        "                for ln in txt.splitlines()[:50]:\n",
        "                    try: v = json.loads(ln)\n",
        "                    except Exception: continue\n",
        "                    if fc is None and isinstance(v.get('cwd'), str):\n",
        "                        if not match_dir(v['cwd']): fc = ''; break\n",
        "                        fc = v['cwd']\n",
        "                    if not fp and v.get('type') == 'user' and not v.get('isSidechain') and not v.get('isMeta'):\n",
        "                        mc = (v.get('message') or {}).get('content')\n",
        "                        if isinstance(mc, str) and mc.strip(): fp = mc\n",
        "                        elif isinstance(mc, list):\n",
        "                            ts = [b.get('text','') for b in mc if isinstance(b,dict) and b.get('type')=='text' and b.get('text','').strip()]\n",
        "                            if ts: fp = '\\n'.join(ts)\n",
        "                if fc: items.append({'p': 'claude', 's': sid, 'a': aid, 'l': lbl, 'c': fc, 't': fp[:200], 'u': mt})\n",
        "    elif prov == 'codex':\n",
        "        sess = os.path.join(base, 'sessions')\n",
        "        if not os.path.isdir(sess) or os.path.islink(sess): continue\n",
        "        stack = [(sess, 0)]\n",
        "        while stack:\n",
        "            cur, dep = stack.pop()\n",
        "            if dep > 5: continue\n",
        "            try: names = os.listdir(cur)\n",
        "            except OSError: continue\n",
        "            for fn in names[:500]:\n",
        "                p = os.path.join(cur, fn)\n",
        "                try: st = os.lstat(p)\n",
        "                except OSError: continue\n",
        "                if stat.S_ISLNK(st.st_mode): continue\n",
        "                if stat.S_ISDIR(st.st_mode): stack.append((p, dep + 1)); continue\n",
        "                if not fn.endswith('.jsonl') or not stat.S_ISREG(st.st_mode): continue\n",
        "                got = open_reg(p)\n",
        "                if not got: continue\n",
        "                txt, mt = got; mid, fc, fp = None, None, ''\n",
        "                for ln in txt.splitlines()[:50]:\n",
        "                    try: v = json.loads(ln)\n",
        "                    except Exception: continue\n",
        "                    vt = v.get('type')\n",
        "                    if vt == 'session_meta':\n",
        "                        pl = v.get('payload') or {}\n",
        "                        if isinstance(pl.get('id'), str): mid = pl['id']\n",
        "                        if isinstance(pl.get('cwd'), str):\n",
        "                            if not match_dir(pl['cwd']): fc = ''; break\n",
        "                            fc = pl['cwd']\n",
        "                    elif not fp and vt == 'response_item':\n",
        "                        pl = v.get('payload') or {}\n",
        "                        if pl.get('type') == 'message' and pl.get('role') == 'user':\n",
        "                            for b in (pl.get('content') or []):\n",
        "                                if isinstance(b, dict) and isinstance(b.get('text'), str) and not b['text'].lstrip().startswith(('<environment_context>', '<permissions instructions>', '<user_instructions>', '<INSTRUCTIONS>', '# AGENTS.md instructions')):\n",
        "                                    if b['text'].strip(): fp = b['text']; break\n",
        "                sid = mid or (fn[:-6][-36:] if fn.startswith('rollout-') and len(fn[:-6]) > 36 else fn[:-6])\n",
        "                if fc and sid: items.append({'p': 'codex', 's': sid, 'a': aid, 'l': lbl, 'c': fc, 't': fp[:200], 'u': mt})\n",
        "print('LICO_JSON=' + json.dumps({'cwd': canon_cwd, 'items': items}))\n",
    );
    let inner = format!("python3 -c {} {} {}", shell_quote(py), shell_quote(cwd_arg), shell_quote(&accts_json));
    let (ok, stdout) = run_ssh_bounded(shared, host, &inner, 512 * 1024, REMOTE_OP_TIMEOUT_SECS)?;
    if !ok {
        return Err("ssh_unreachable");
    }
    for line in stdout.lines() {
        let trimmed = line.trim_end_matches('\r');
        if let Some(code) = trimmed.strip_prefix("LICO_ERR=") {
            return Err(map_remote_err_pub(code, "folder_unreadable"));
        }
        if let Some(raw_json) = trimmed.strip_prefix("LICO_JSON=") {
            let parsed: Value = serde_json::from_str(raw_json).map_err(|_| "folder_unreadable")?;
            let canon = parsed["cwd"]
                .as_str()
                .filter(|s| s.starts_with('/') && valid_path_shape(s))
                .map(|s| norm_path(s).to_string());
            let is_glob = raw_cwd.is_none();
            let mut out = Vec::new();
            for entry in parsed["items"].as_array().into_iter().flatten() {
                let Some(prov) = entry["p"].as_str().filter(|p| matches!(*p, "claude" | "codex")) else { continue };
                let Some(sid) = entry["s"].as_str().filter(|s| valid_provider_session(s)) else { continue };
                let aid = entry["a"].as_str().map(str::to_string);
                let lbl = entry["l"].as_str().map(str::to_string);
                let c = entry["c"].as_str().filter(|s| valid_path_shape(s)).map(|s| norm_path(s).to_string());
                let raw_t = entry["t"].as_str().unwrap_or("");
                let u = entry["u"].as_u64().unwrap_or(0);
                out.push(ChatItem {
                    provider: prov.to_string(),
                    provider_session: sid.to_string(),
                    account: aid,
                    account_label: lbl,
                    ssh_host: Some(host.to_string()),
                    cwd: if is_glob { None } else { canon.clone().or(c) },
                    global: is_glob,
                    title: clean_title(raw_t, prov, sid),
                    updated_at: u,
                    open_session: None,
                    open_state: None,
                    file: None,
                    turns: None,
                    recorded: true,
                    live: None,
                    subagents: 0,
                    deleted: false,
                });
            }
            return Ok((canon, out));
        }
    }
    Err("folder_unreadable")
}

pub(super) fn locate_codex_file(home: &Path, resume_id: &str) -> Option<PathBuf> {
    fn search(dir: &Path, depth: usize, left: &mut usize, rid: &str, fallback: &mut Option<PathBuf>) -> Option<PathBuf> {
        if depth > 5 || *left == 0 || !real_dir(dir) {
            return None;
        }
        let entries = std::fs::read_dir(dir).ok()?;
        for entry in entries.flatten() {
            if *left == 0 {
                return None;
            }
            let p = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
            if meta.file_type().is_dir() {
                if let Some(found) = search(&p, depth + 1, left, rid, fallback) {
                    return Some(found);
                }
            } else if meta.file_type().is_file() {
                *left -= 1;
                let Some(name) = p.file_name().and_then(|n| n.to_str()) else { continue };
                let Some(stem) = name.strip_suffix(".jsonl") else { continue };
                if stem == rid || stem.ends_with(&format!("-{rid}")) {
                    return Some(p);
                }
                if fallback.is_none() {
                    if let Some((file, _, _)) = open_regular_nofollow(&p) {
                        let mut first = String::new();
                        if BufReader::new(file.take(8192)).read_line(&mut first).is_ok() {
                            if let Ok(v) = serde_json::from_str::<Value>(&first) {
                                if v.pointer("/payload/id").and_then(Value::as_str) == Some(rid) {
                                    *fallback = Some(p);
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }
    let mut left = MAX_SCAN_FILES;
    let mut fallback = None;
    search(&home.join("sessions"), 0, &mut left, resume_id, &mut fallback).or(fallback)
}

/// The most a compressed record may hold, decoded, for the opening of a tab to read it (`M25-P34`): the stream cannot be entered at its end, so what is said last is found by decoding all of it,
/// and a bound keeps that to about two seconds (the whole check of this machine reads 34 GB decoded in 286 s, about 120 MB a second). A record that holds more opens without its past (as one that cannot be read does), and says what is said from there on.
const MAX_SEED_DECODED: u64 = 256 << 20;

/// What was said last in a Codex record that is compressed, read through the adapter of `records` (which decodes it as a stream in a bounded memory, and refuses by name a record of a version
/// that was not measured, one that does not decode and one over the bound): nothing when it is refused.
fn packed_turns(home: &Path, resume_id: &str, decoded_bound: u64) -> Vec<Turn> {
    crate::records::read_codex_bounded(home, resume_id, MAX_SEED_BYTES as usize, decoded_bound)
        .map(|found| found.said.into_iter().map(|s| (s.user, s.text, s.at)).collect())
        .unwrap_or_default()
}

/// One thing said, as a record keeps it: whose, what, and when (seconds; `None` when the line carries no readable time).
pub(crate) type Turn = (bool, String, Option<u64>);

/// The last `MAX_SEED_BYTES` of a record: what a resumed conversation opens with is the end of it (`M25-P31`; before, the front of a long record was read). The line the cut falls in is
/// not whole and is dropped by the reader, which skips what is not JSON.
fn tail_of<R: Read + Seek>(mut file: R) -> std::io::Take<R> {
    if let Ok(len) = file.seek(SeekFrom::End(0)) {
        let _ = file.seek(SeekFrom::Start(len.saturating_sub(MAX_SEED_BYTES)));
    }
    file.take(MAX_SEED_BYTES)
}

fn read_turns_from_jsonl(provider: &str, reader: impl Read) -> Vec<Turn> {
    read_turns(provider, reader, true)
}

/// The things said in a record, taken one line of it at a time (`M25-P20`): the one place that decides what a saying is, for the opening of a tab, the follower and the adapters of `records`.
/// Only the newest `limit` bytes of text are kept (the oldest sayings go first, and are counted in `dropped`), so that a record of a gigabyte is read in a bounded memory.
pub(crate) struct Sayings {
    claude: bool,
    turns: VecDeque<Turn>,
    events: VecDeque<Turn>,
    bytes: usize,
    limit: usize,
    /// How many sayings were dropped from the front because of the bound.
    pub(crate) dropped: usize,
}

impl Sayings {
    pub(crate) fn new(provider: &str, limit: usize) -> Sayings {
        Sayings { claude: provider == "claude", turns: VecDeque::new(), events: VecDeque::new(), bytes: 0, limit, dropped: 0 }
    }

    fn keep(&mut self, event: bool, turn: Turn) {
        self.bytes += turn.1.len();
        let queue = if event { &mut self.events } else { &mut self.turns };
        queue.push_back(turn);
        while self.bytes > self.limit {
            let oldest = if event { self.events.pop_front() } else { self.turns.pop_front() };
            let Some(old) = oldest else { break };
            self.bytes -= old.1.len();
            self.dropped += 1;
        }
    }

    /// One line of the record, parsed.
    pub(crate) fn feed(&mut self, v: &Value) {
        let at = v.get("timestamp").and_then(Value::as_str).and_then(crate::quota::parse_iso8601_ts); // both programs stamp every line of the record
        if self.claude {
            let user = match v.get("type").and_then(Value::as_str) {
                Some("user") => true,
                Some("assistant") => false,
                _ => return,
            };
            if let Some(t) = claude_msg_text(v, user) {
                self.keep(false, (user, t, at));
            }
        } else if let Some((user, text)) = codex_msg_text(v) {
            self.keep(false, (user, text, at));
        } else if v.get("type").and_then(Value::as_str) == Some("event_msg") {
            let ptype = v.pointer("/payload/type").and_then(Value::as_str).unwrap_or("");
            let said = v.pointer("/payload/message").and_then(Value::as_str).filter(|m| !m.trim().is_empty());
            match (ptype, said) {
                ("user_message", Some(m)) if !is_codex_system_text(m) => self.keep(true, (true, m.to_string(), at)),
                ("agent_message", Some(m)) => self.keep(true, (false, m.to_string(), at)),
                _ => {}
            }
        }
    }

    /// What was said, oldest first. `fallback`: a record that has no message of its own is read from its events (what opening a conversation does); the follower does not, a message and its
    /// event are two lines that may fall on two sides of a look, and a thing said would be shown twice.
    pub(crate) fn finish(self, fallback: bool) -> Vec<Turn> {
        if self.turns.is_empty() && fallback {
            self.events.into()
        } else {
            self.turns.into()
        }
    }
}

/// The things said in the lines of a record, as `Sayings` takes them.
pub(super) fn read_turns(provider: &str, reader: impl Read, fallback: bool) -> Vec<Turn> {
    let mut said = Sayings::new(provider, usize::MAX);
    for line in BufReader::new(reader).lines().flatten() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            said.feed(&v);
        }
    }
    said.finish(fallback)
}

fn read_ssh_turns(shared: &Shared, host: &str, account_id: &str, provider: &str, resume_id: &str) -> Vec<Turn> {
    let py = concat!(
        "import os, stat, sys\n",
        "aid, prov, rid = sys.argv[1], sys.argv[2], sys.argv[3]\n",
        "base = os.path.realpath(os.path.join(os.path.expanduser('~'), '.local', 'state', 'lico', 'accounts', aid, prov))\n",
        "flags = os.O_RDONLY | getattr(os, 'O_NOFOLLOW', 0) | getattr(os, 'O_NONBLOCK', 0)\n",
        "target = None\n",
        "if prov == 'claude':\n",
        "    proj = os.path.join(base, 'projects')\n",
        "    if os.path.isdir(proj) and not os.path.islink(proj):\n",
        "        for d in os.listdir(proj)[:500]:\n",
        "            cand = os.path.join(proj, d, rid + '.jsonl')\n",
        "            if os.path.isfile(cand) and not os.path.islink(cand): target = cand; break\n",
        "else:\n",
        "    sess = os.path.join(base, 'sessions')\n",
        "    stack = [(sess, 0)] if (os.path.isdir(sess) and not os.path.islink(sess)) else []\n",
        "    while stack and not target:\n",
        "        cur, dep = stack.pop()\n",
        "        if dep > 5: continue\n",
        "        for fn in os.listdir(cur)[:500]:\n",
        "            p = os.path.join(cur, fn)\n",
        "            try: st = os.lstat(p)\n",
        "            except OSError: continue\n",
        "            if stat.S_ISLNK(st.st_mode): continue\n",
        "            if stat.S_ISDIR(st.st_mode): stack.append((p, dep + 1))\n",
        "            elif fn == rid + '.jsonl' or fn.endswith('-' + rid + '.jsonl'): target = p; break\n",
        "if target:\n",
        "    fd = os.open(target, flags)\n",
        "    st = os.fstat(fd)\n",
        "    if stat.S_ISREG(st.st_mode):\n",
        "        if st.st_size > 262144: os.lseek(fd, st.st_size - 262144, os.SEEK_SET)\n",
        "        sys.stdout.buffer.write(os.read(fd, 262144))\n",
        "    os.close(fd)\n",
    );
    let inner = format!(
        "python3 -c {} {} {} {}",
        shell_quote(py),
        shell_quote(account_id),
        shell_quote(provider),
        shell_quote(resume_id)
    );
    let Ok((true, stdout)) = run_ssh_bounded(shared, host, &inner, MAX_SEED_BYTES as usize, REMOTE_OP_TIMEOUT_SECS) else {
        return Vec::new();
    };
    read_turns_from_jsonl(provider, stdout.as_bytes())
}

/// The tail of what was said in a conversation of `agy`, read from the program's own store (`M25-P26`) by the pages that hold it, and not by asking the program to bring the conversation
/// back: the program keeps all of it in memory when it resumes one. Also where the page above the tail starts (`None` when nothing is above). Nothing when the store cannot be read (no
/// file, another shape, a store that is changing under the read): the session then shows what it says from here on, as before. The last is the newest step of the store, where a follower goes on from.
fn read_agy_turns(shared: &Shared, account: Option<&str>, resume_id: &str) -> (Vec<Turn>, Option<i64>, Option<i64>) {
    let home = match account {
        Some(acc) => shared.accounts.lock().unwrap().homes(acc).map(|h| h.provider_home),
        None => super::agy::home(),
    };
    let Some(path) = home.and_then(|h| lico_agy_store::store_path(&h, resume_id)) else { return (Vec::new(), None, None) };
    let limits = lico_agy_store::Limits { said: MAX_SEED_TURNS, bytes: MAX_SEED_BYTES as usize, rows: AGY_SEED_ROWS };
    match lico_agy_store::read_page(&path, None, limits) {
        Ok(page) => (page.said.into_iter().map(|s| (s.user, s.text, u64::try_from(s.at).ok().filter(|at| *at > 0))).collect(), page.next_before, page.top),
        Err(_) => (Vec::new(), None, None),
    }
}

/// The time of each saying, a saying that has none taking the time of the one before it (the first of them, of the next that has one): the times of a conversation only go forward, and a line is
/// never stamped with the moment of opening while its neighbours have the real time. All `None` when no saying has any (then the lines are stamped as they are written, as before).
fn filled(turns: &[Turn]) -> Vec<Option<u64>> {
    let mut last = turns.iter().find_map(|t| t.2);
    turns.iter().map(|t| { last = t.2.or(last); last }).collect()
}

/// The lines of the log for one thing said, as the session records them: a person's words marked `>> `, the program's as the agents' record keeps them; at most `MAX_LINES_PER_TURN` lines.
pub(crate) fn turn_lines(is_user: bool, text: &str) -> Vec<String> {
    text.lines()
        .take(MAX_LINES_PER_TURN)
        .enumerate()
        .map(|(idx, raw_line)| {
            if is_user {
                let prefix = if idx == 0 { ">> " } else { ">>   " };
                clip(&sanitize(&format!("{prefix}{raw_line}")), 4096)
            } else {
                lico_text::leads::agent_record(raw_line, 4096)
            }
        })
        .collect()
}

/// Pre-seeds recent sanitized user and assistant lines from `resume_id`'s `.jsonl` transcript into `s`
/// so a session resumed from `[ Chats ]` immediately displays its prior conversation context and title.
pub fn seed_resumed_transcript(shared: &Shared, s: &mut Session, resume_id: &str) {
    if !valid_provider_session(resume_id) {
        return;
    }
    let remote = s
        .account
        .as_deref()
        .and_then(|acc| shared.accounts.lock().unwrap().ssh_host(acc).map(|h| (acc.to_string(), h)));
    let (mut above, mut followed_to) = (None, None);
    let turns = if s.provider == "agy" {
        let (turns, next, top) = read_agy_turns(shared, s.account.as_deref(), resume_id);
        (above, followed_to) = (next, top);
        turns
    } else if let Some((acc_id, host)) = remote {
        read_ssh_turns(shared, &host, &acc_id, s.provider, resume_id)
    } else if s.provider == "claude" {
        crate::provider_record::home_of(shared, s.account.as_deref())
            .and_then(|h| crate::provider_record::locate(&h, resume_id).ok())
            .map(|f| {
                followed_to = f.metadata().ok().and_then(|m| i64::try_from(m.len()).ok()); // what is said after what was read is followed from here
                read_turns_from_jsonl("claude", tail_of(f))
            })
            .unwrap_or_default()
    } else {
        let home = match s.account.as_deref() {
            Some(acc) => shared.accounts.lock().unwrap().homes(acc).map(|h| h.provider_home),
            None => unbound_codex_home(),
        };
        match home {
            None => Vec::new(),
            Some(h) => match locate_codex_file(&h, resume_id).and_then(|p| open_regular_nofollow(&p)) {
                Some((f, len, _)) => {
                    followed_to = i64::try_from(len).ok();
                    read_turns_from_jsonl("codex", tail_of(f))
                }
                None => packed_turns(&h, resume_id, MAX_SEED_DECODED), // no plain record: the conversation may be one that Codex compressed (nothing of it is followed: it is not written to)
            },
        }
    };

    if s.auto_title.is_none() {
        s.auto_title = turns.iter().filter(|(u, _, _)| *u).find_map(|(_, first_user, _)| derive_auto_title(first_user));
    }
    let start_idx = turns.len().saturating_sub(MAX_SEED_TURNS);
    let times = filled(&turns[start_idx..]);
    s.append_at(format!("[provider reconnected] resumed {resume_id}").into_bytes(), times.first().copied().flatten()); // before the first saying, so the times go forward
    for ((is_user, text, _), at) in turns[start_idx..].iter().zip(times) {
        for line in turn_lines(*is_user, text) {
            s.append_at(line.into_bytes(), at); // the time it was said, not the time of opening (`M25-P31`)
        }
    }
    if s.provider == "agy" {
        lico_agy_store::cursor::write(&s.log_view().dir, &s.id, above); // where the page above the tail starts, for the scroll up
    }
    if let Some(pos) = followed_to {
        lico_agy_store::cursor::write_pos(&s.log_view().dir, &s.id, pos); // where a follower of a conversation that another process holds goes on from (`M25-P32`)
    }
    s.last_active_at = crate::session::now_secs();
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKED_ID: &str = "0f3a9c52-1111-4222-8333-444455556666";

    #[test]
    fn the_numbers_of_a_step_of_agy_hold_the_lines_the_seeding_keeps_of_a_saying() {
        assert_eq!(lico_agy_store::LINES, MAX_LINES_PER_TURN);
    }

    /// A home whose sessions tree holds the frames `bytes` as the compressed record of `id`.
    fn packed_home(id: &str, bytes: &[u8]) -> PathBuf {
        let home = std::env::temp_dir().join(format!("lico_seed_{}", lico_util::random::random_hex(6)));
        let dir = home.join("sessions").join("2026").join("11").join("01");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("rollout-2026-11-01T10-00-00-{id}.jsonl.zst")), bytes).unwrap();
        home
    }

    #[test]
    fn the_past_of_a_resumed_compressed_conversation_is_read_from_its_stream_in_order_and_is_nothing_when_it_cannot_be_read() {
        let whole = crate::records::fixture("codex_400");
        let home = packed_home(PACKED_ID, whole);
        let turns = packed_turns(&home, PACKED_ID, MAX_SEED_DECODED);
        assert_eq!(turns.len(), 800, "400 questions and 400 answers");
        assert!(turns[0].0 && turns[0].1 == "question number 0 about the old build", "{:?}", turns[0]);
        assert!(!turns[799].0 && turns[799].1 == "answer number 399 about the old build", "{:?}", turns[799]);
        assert!(turns.iter().all(|t| t.2.is_some()), "each saying has its time");
        assert!(packed_turns(&home, "1f3a9c52-1111-4222-8333-444455556666", MAX_SEED_DECODED).is_empty(), "no such conversation");
        assert!(packed_turns(&home, PACKED_ID, 150_362).is_empty(), "a record that decodes to more than the bound shows no past, not the first part of it");
        assert_eq!(packed_turns(&home, PACKED_ID, 150_363).len(), 800, "and one that decodes to the bound is read whole");
        let cut = packed_home(PACKED_ID, &whole[..whole.len() / 2]);
        assert!(packed_turns(&cut, PACKED_ID, MAX_SEED_DECODED).is_empty(), "a record that is cut off shows no past, not the first half of it");
        std::fs::remove_dir_all(&home).unwrap();
        std::fs::remove_dir_all(&cut).unwrap();
    }

    #[test]
    fn what_a_follower_looks_for_is_a_plain_record_and_never_a_compressed_one() {
        let home = packed_home(PACKED_ID, crate::records::fixture("codex_one"));
        assert_eq!(locate_codex_file(&home, PACKED_ID), None, "a compressed file has no byte position to follow from");
        let day = home.join("sessions").join("2026").join("11").join("01");
        let plain = day.join(format!("rollout-2026-11-01T10-00-00-{PACKED_ID}.jsonl"));
        std::fs::write(&plain, "{}\n").unwrap();
        assert_eq!(locate_codex_file(&home, PACKED_ID), Some(plain), "the plain record that Codex writes when the conversation goes on is found");
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// What was said and by whom, without the times (those have their own tests).
    fn said_in(provider: &str, reader: impl Read) -> Vec<(bool, String)> {
        read_turns_from_jsonl(provider, reader).into_iter().map(|(user, text, _)| (user, text)).collect()
    }

    #[test]
    fn the_transcript_of_a_resumed_claude_chat_has_what_was_said_and_not_the_markup_of_a_command_or_orcas_wake_up() {
        let text = r#"{"type":"user","message":{"role":"user","content":"<command-name>/model</command-name>\n<command-message>model</command-message>\n<command-args></command-args>"}}
{"type":"user","message":{"role":"user","content":"<local-command-stdout>Kept model as `Sonnet`</local-command-stdout>"}}
{"type":"user","message":{"role":"user","content":"You have 1 orchestration message. Run `orca orchestration check --terminal term_1`."}}
{"type":"user","message":{"role":"user","content":"<command-name>/orchestration</command-name>\n<command-args>fix the bug</command-args>"}}
{"type":"user","message":{"role":"user","content":"plan the release"}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}}
"#;
        let turns = said_in("claude", std::io::Cursor::new(text.as_bytes().to_vec()));
        assert_eq!(turns, vec![(true, "/orchestration fix the bug".to_string()), (true, "plan the release".to_string()), (false, "done".to_string())]);
        assert_eq!(turns.iter().filter(|(user, _)| *user).find_map(|(_, first)| derive_auto_title(first)).as_deref(), Some("plan the release"), "a command with words is no title, as before");
    }

    #[test]
    fn the_transcript_of_a_resumed_codex_chat_has_no_wake_up_sentence_either_as_a_record_or_as_an_event() {
        let wake_up = "You have 1 orchestration message. Run `orca orchestration check`.";
        let item = |text: &str| json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": text}]}}).to_string();
        let event = |text: &str| json!({"type": "event_msg", "payload": {"type": "user_message", "message": text}}).to_string();
        let both = [item(wake_up), item("fix the sidebar")].join("\n");
        assert_eq!(said_in("codex", std::io::Cursor::new(both.into_bytes())), vec![(true, "fix the sidebar".to_string())]);
        let events = [event(wake_up), event("fix the sidebar")].join("\n");
        assert_eq!(said_in("codex", std::io::Cursor::new(events.into_bytes())), vec![(true, "fix the sidebar".to_string())]);
    }

    #[test]
    fn each_saying_of_a_claude_or_codex_record_carries_the_time_of_its_line() {
        let claude = r#"{"type":"user","timestamp":"2026-11-27T23:29:05.123Z","message":{"role":"user","content":"first question"}}
{"type":"assistant","timestamp":"2026-11-27T23:29:40.000Z","message":{"role":"assistant","content":[{"type":"text","text":"first answer"}]}}
{"type":"user","message":{"role":"user","content":"a line with no time"}}
{"type":"user","timestamp":"not a time","message":{"role":"user","content":"a line with a bad time"}}
{"type":"user","timestamp":"2026-11-28T01:07:00+09:00","message":{"role":"user","content":"a line with an offset"}}
"#;
        let turns = read_turns_from_jsonl("claude", std::io::Cursor::new(claude.as_bytes().to_vec()));
        assert_eq!(turns.iter().map(|t| t.2).collect::<Vec<_>>(), vec![Some(1_795_822_145), Some(1_795_822_180), None, None, Some(1_795_795_620)]);
        let codex = |at: &str, text: &str| json!({"timestamp": at, "type": "response_item", "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": text}]}}).to_string();
        let turns = read_turns_from_jsonl("codex", std::io::Cursor::new(codex("2026-11-28T00:00:00Z", "said").into_bytes()));
        assert_eq!(turns, vec![(false, "said".to_string(), Some(1_795_824_000))]);
        let event = json!({"timestamp": "2026-11-28T00:00:01Z", "type": "event_msg", "payload": {"type": "agent_message", "message": "by event"}}).to_string();
        assert_eq!(read_turns_from_jsonl("codex", std::io::Cursor::new(event.into_bytes())), vec![(false, "by event".to_string(), Some(1_795_824_001))], "the fallback of events has the time too");
    }

    #[test]
    fn a_saying_without_a_time_takes_the_one_before_it_and_the_first_takes_the_next_and_none_at_all_is_none() {
        let turn = |at: Option<u64>| (true, "x".to_string(), at);
        assert_eq!(filled(&[turn(None), turn(Some(5)), turn(None), turn(Some(9)), turn(None)]), vec![Some(5), Some(5), Some(5), Some(9), Some(9)]);
        assert_eq!(filled(&[turn(None), turn(None)]), vec![None, None], "no time anywhere: the lines are stamped as they are written, as before");
        assert!(filled(&[]).is_empty());
    }

    #[test]
    fn a_record_longer_than_the_limit_is_read_from_its_end() {
        let line = |n: usize| format!("{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"question {n:06} {}\"}}}}\n", "x".repeat(1000));
        let mut record = String::new();
        let mut n = 0;
        while (record.len() as u64) < MAX_SEED_BYTES * 3 {
            record.push_str(&line(n));
            n += 1;
        }
        let turns = said_in("claude", tail_of(std::io::Cursor::new(record.clone().into_bytes())));
        let last = format!("question {:06}", n - 1);
        assert!(turns.last().is_some_and(|(_, text)| text.starts_with(&last)), "the end of the conversation opens: {:?}", turns.last().map(|t| &t.1[..20]));
        assert!(turns.iter().all(|(_, text)| !text.starts_with("question 000000")), "and not the front of it");
        assert!(turns.len() > 24 && (turns.len() as u64) * 1000 < MAX_SEED_BYTES * 2, "{} turns, the cut line is dropped, not read", turns.len());
        let short = said_in("claude", tail_of(std::io::Cursor::new(line(1).into_bytes())));
        assert_eq!(short.len(), 1, "a record shorter than the limit is read whole");
    }

    #[test]
    fn a_cut_that_falls_inside_a_letter_of_three_bytes_costs_only_the_cut_line() {
        let line = |n: usize| format!("{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"질문 {n:06} {}\"}}}}\n", "가".repeat(300));
        for pad in 0..3 {   // the front of the record moves by one byte each time, so the cut falls on each of the three bytes of a letter
            let mut record = "x".repeat(pad);
            record.push('\n');
            let mut n = 0;
            while (record.len() as u64) < MAX_SEED_BYTES * 3 {
                record.push_str(&line(n));
                n += 1;
            }
            let turns = said_in("claude", tail_of(std::io::Cursor::new(record.into_bytes())));
            assert!(turns.last().is_some_and(|(_, text)| text.starts_with(&format!("질문 {:06}", n - 1))), "pad {pad}: the end of the conversation opens");
            assert!(turns.len() > 24, "pad {pad}: {} turns, only the cut line is lost", turns.len());
        }
    }
}
