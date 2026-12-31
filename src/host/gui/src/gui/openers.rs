//! Pure-Rust user file-opener rules (`openers.toml`) and default preview classification (`M33-P96`).
//!
//! Reads `$XDG_CONFIG_HOME/lico/openers.toml` (fallback `$HOME/.config/lico/openers.toml`; on Windows
//! `%APPDATA%\lico\openers.toml` / `%USERPROFILE%\.config\lico\openers.toml`). Refuses symlinks, caps
//! file size at 64 KiB, and parses `cmd ...` directly into argv tokens with zero shell execution.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Maximum accepted size of `openers.toml`.
pub const MAX_OPENERS_BYTES: u64 = 64 * 1024;

/// How a clicked file entry should be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OpenRoute {
    /// Render inside Lico's built-in Markdown viewer.
    MarkdownHere,
    /// Open through `hostd`'s on-demand loopback preview server (`preview.open`).
    Preview,
    /// Hand off to the operating system's default application.
    System,
    /// Launch a user-configured executable directly with parsed argv (no shell).
    Custom(Vec<String>),
    /// Open inside Lico's bounded text preview pane.
    TextHere,
}

/// Loaded `openers.toml` overrides keyed by lowercase extension without leading dot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Openers {
    rules: BTreeMap<String, OpenRoute>,
}

impl Openers {
    /// Resolves the opener route for `name`, preferring user overrides over `default_route`.
    pub(crate) fn resolve(&self, name: &str, remote: bool) -> OpenRoute {
        let ext = file_ext(name);
        if let Some(route) = self.rules.get(&ext) {
            return route.clone();
        }
        default_route(name, remote)
    }

    /// Loads overrides from the platform default config path, returning defaults when absent or invalid.
    pub(crate) fn load_default() -> Self {
        config_path().and_then(|p| load_from(&p).ok().flatten()).unwrap_or_default()
    }
}

/// Returns the platform-appropriate path to `openers.toml`.
pub(crate) fn config_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let p = PathBuf::from(appdata);
            if p.is_absolute() {
                return Some(p.join("lico").join("openers.toml"));
            }
        }
        return std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".config").join("lico").join("openers.toml"));
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            let p = PathBuf::from(xdg);
            if p.is_absolute() {
                return Some(p.join("lico").join("openers.toml"));
            }
        }
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("lico").join("openers.toml"))
    }
}

/// Default built-in route classifier before any user `openers.toml` overrides.
pub(crate) fn default_route(name: &str, remote: bool) -> OpenRoute {
    match file_ext(name).as_str() {
        "md" | "markdown" => OpenRoute::MarkdownHere,
        "pdf" | "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "avif" | "bmp" | "ico" | "mp4" | "webm" | "mkv" | "mov" | "mp3" | "wav" | "ogg" | "flac" | "m4a" | "csv" | "tsv" | "json" | "jsonl" | "glb" | "gltf" | "obj" | "stl" => OpenRoute::Preview,
        _ if remote => OpenRoute::TextHere,
        _ => OpenRoute::System,
    }
}

/// Reads and parses `openers.toml` from `path`, refusing symlinks and files over 64 KiB.
pub(crate) fn load_from(path: &Path) -> Result<Option<Openers>, String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot stat openers config: {e}")),
    };
    if meta.file_type().is_symlink() {
        return Err("openers config must not be a symlink".into());
    }
    if !meta.file_type().is_file() {
        return Err("openers config must be a regular file".into());
    }
    if meta.len() > MAX_OPENERS_BYTES {
        return Err("openers config exceeds 64 KiB limit".into());
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("cannot read openers config: {e}"))?;
    parse(&raw).map(Some)
}

/// Parses `openers.toml` text supporting optional `[openers]`, `#` comments, quoted values, and direct argv `cmd ...`.
pub(crate) fn parse(input: &str) -> Result<Openers, String> {
    let mut rules = BTreeMap::new();
    let mut in_openers = true;
    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let section = rest.strip_suffix(']').map(str::trim).ok_or_else(|| format!("line {line_no}: unclosed section header"))?;
            if section != "openers" {
                return Err(format!("line {line_no}: unsupported section [{section}]"));
            }
            in_openers = true;
            continue;
        }
        if !in_openers {
            continue;
        }
        let (raw_key, raw_val) = line.split_once('=').ok_or_else(|| format!("line {line_no}: expected ext = \"rule\""))?;
        let key = raw_key.trim().trim_start_matches('.').to_ascii_lowercase();
        if key.is_empty() || key.len() > 16 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) {
            return Err(format!("line {line_no}: invalid extension key"));
        }
        let val = unquote_toml(raw_val.trim()).map_err(|e| format!("line {line_no}: {e}"))?;
        let route = parse_route(&val).map_err(|e| format!("line {line_no}: {e}"))?;
        rules.insert(key, route);
    }
    Ok(Openers { rules })
}

/// Converts a parsed `OpenRoute::Custom(argv)` into `(program, args)` with `%f` substitution or trailing append.
pub(crate) fn build_command(argv: &[String], file_path: &str) -> Option<(String, Vec<String>)> {
    let (program, rest) = argv.split_first()?;
    if program.is_empty() || program.contains('\0') || file_path.contains('\0') {
        return None;
    }
    let mut replaced = false;
    let mut args = Vec::with_capacity(rest.len() + 1);
    for arg in rest {
        if arg.contains("%f") {
            replaced = true;
            args.push(arg.replace("%f", file_path));
        } else {
            args.push(arg.clone());
        }
    }
    if !replaced {
        args.push(file_path.to_string());
    }
    Some((program.clone(), args))
}

fn file_ext(name: &str) -> String {
    name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).map_or_else(String::new, |(_, e)| e.to_ascii_lowercase())
}

fn parse_route(val: &str) -> Result<OpenRoute, String> {
    let t = val.trim();
    match t.to_ascii_lowercase().as_str() {
        "preview" => Ok(OpenRoute::Preview),
        "system" => Ok(OpenRoute::System),
        "text" => Ok(OpenRoute::TextHere),
        "md" | "markdown" => Ok(OpenRoute::MarkdownHere),
        _ => {
            let rest = t.strip_prefix("cmd ").or_else(|| t.strip_prefix("CMD ")).ok_or_else(|| format!("unknown rule '{t}'"))?;
            let argv = split_argv(rest)?;
            if argv.is_empty() || argv[0].is_empty() {
                return Err("cmd rule requires a program".into());
            }
            Ok(OpenRoute::Custom(argv))
        }
    }
}

fn strip_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '#' if !in_single && !in_double => return &line[..i],
            _ => {}
        }
    }
    line
}

fn unquote_toml(raw: &str) -> Result<String, String> {
    if let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('n') => return Err("newlines are not allowed in opener rule".into()),
                    Some('r') => return Err("carriage returns are not allowed in opener rule".into()),
                    Some('t') => out.push('\t'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => return Err("trailing backslash".into()),
                }
            } else if ch == '\0' {
                return Err("NUL byte not allowed".into());
            } else {
                out.push(ch);
            }
        }
        return Ok(out);
    }
    if let Some(inner) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        if inner.contains('\0') {
            return Err("NUL byte not allowed".into());
        }
        return Ok(inner.to_string());
    }
    Err("expected quoted string value".into())
}

fn split_argv(raw: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut has_token = false;
    for ch in raw.chars() {
        if ch == '\0' {
            return Err("NUL byte not allowed in cmd".into());
        }
        if escaped {
            cur.push(ch);
            escaped = false;
            has_token = true;
            continue;
        }
        match ch {
            '\\' if in_double => {
                escaped = true;
                has_token = true;
            }
            '"' if !in_single => {
                in_double = !in_double;
                has_token = true;
            }
            '\'' if !in_double => {
                in_single = !in_single;
                has_token = true;
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if has_token {
                    args.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            c => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if in_single || in_double {
        return Err("unterminated quote in cmd".into());
    }
    if escaped {
        return Err("trailing backslash in cmd".into());
    }
    if has_token {
        args.push(cur);
    }
    Ok(args)
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/openers_tests.rs"]
mod tests;

impl super::App {
    /// Routes a clicked file through `openers.toml` overrides or the on-demand loopback preview server (`M33-P96`).
    /// Returns `true` when handled here; `false` falls back to Lico's standard local/text opener.
    pub(crate) fn open_file_smart(&mut self, ssh_host: Option<&str>, full: &str, name: &str) -> bool {
        let cfg = Openers::load_default();
        let ext = file_ext(name);
        let explicit = cfg.rules.contains_key(&ext);
        let route = cfg.resolve(name, ssh_host.is_some());
        let test_opener = std::env::var("LICO_OPEN_CMD").ok().is_some_and(|s| !s.trim().is_empty());
        match route {
            OpenRoute::Custom(argv) if ssh_host.is_none() => {
                self.spawn_custom_opener(&argv, full, name);
                true
            }
            OpenRoute::Preview if explicit || ssh_host.is_some() || !test_opener => {
                if self.socket.is_empty() {
                    return false;
                }
                self.open_universal_preview(ssh_host, full, name);
                true
            }
            OpenRoute::TextHere if explicit => {
                let _ = self.files_load_preview(full, false);
                true
            }
            OpenRoute::System if explicit && ssh_host.is_none() => {
                self.open_external_target(full, name);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn open_universal_preview(&mut self, ssh_host: Option<&str>, full: &str, name: &str) {
        let mut req = serde_json::json!({"op": "preview.open", "path": full});
        if let Some(h) = ssh_host.filter(|s| !s.is_empty()) {
            req["ssh_host"] = serde_json::json!(h);
        }
        let label = name.to_string();
        self.ui.flash = Some(format!("Opening preview: {name}"));
        self.dirty = true;
        let _ = self.spawn_host_call(req, 15, move |_| super::jobs::AsyncJob::PreviewOpen { name: label });
    }

    pub(crate) fn on_preview_open_done(&mut self, name: &str, reply: serde_json::Value) {
        if reply["ok"] == serde_json::json!(1) {
            if let Some(url) = reply["url"].as_str().filter(|u| u.starts_with("http://127.0.0.1:")) {
                self.open_external_target(url, name);
                self.ui.flash = Some(format!("Opened with system default: {name}"));
                self.dirty = true;
                return;
            }
        }
        let err = reply["error"].as_str().unwrap_or("preview_unavailable");
        self.ui.flash = Some(format!("Preview failed: {err}"));
        self.dirty = true;
    }

    fn spawn_custom_opener(&mut self, argv: &[String], full: &str, name: &str) {
        if std::env::var_os("LICO_NO_AUTO_OPEN").is_some() {
            self.ui.flash = Some(format!("System open suppressed (LICO_NO_AUTO_OPEN): {name}"));
            self.dirty = true;
            return;
        }
        let Some((program, args)) = build_command(argv, full) else { return };
        let mut cmd = std::process::Command::new(&program);
        cmd.args(&args);
        cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        self.ui.flash = Some(match cmd.spawn() {
            Ok(_) => format!("Opened with system default: {name}"),
            Err(_) => format!("Could not run {program} for {name}."),
        });
        self.dirty = true;
    }
}
