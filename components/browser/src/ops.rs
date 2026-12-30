//! The operations of the browser (`browser.open`, `browser.list`, `browser.close`, `browser.shot`) and the manager behind them: the table of tabs, at most two engines (one for
//! ordinary tabs, one for tabs that opted into `local`), and nothing running when there is no tab. Registered through the driver port; the hubs never name this module.

use super::engine::{self, Problem, Where, ARCHIVE_SHA256, ARCHIVE_URL, ENGINE_SHA256, RELEASE};
use super::fonts;
use super::installer::{self, Source};
use super::supervisor::{self, Cmd, Engine, Entry, Hub, Setup};
use super::Surface;
use lico_driver::{Opaque, Ops};
use lico_browser_view::{EngineEvent, Phase, Tab};
use lico_engine::{self as pack, Failure};
use serde_json::{json, Map, Value};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// The most tabs the browser holds (all engines together): each is a page in the engine, and on Lico's side at most one compressed frame (4 MiB) and, while it is painted, one
/// decoded picture (9.2 MB at the largest size).
pub const MAX_TABS: usize = 8;
/// The size a tab opened from the command line is shown at (no window yet, so the screencast has a size to run at).
pub const DEFAULT_AREA: (u32, u32) = (1024, 768);
/// How long `browser.shot` waits for a first frame.
pub const SHOT_WAIT: Duration = Duration::from_secs(3);

pub const NAMES: [&str; 13] = ["browser.open", "browser.list", "browser.close", "browser.shot", "browser.show", "browser.resize", "browser.hide", "browser.go", "browser.nav", "browser.watch", "browser.input", "browser.reopen", "browser.forget"];

/// `op`, `v` and `id` are the fields every request may carry.
pub fn valid_common(key: &str, v: &Value) -> bool {
    match key {
        "op" => true,
        "v" => v.as_i64() == Some(1),
        _ => matches!(v, Value::String(s) if !s.is_empty() && s.len() <= 64),
    }
}

type Reply = Result<Map<String, Value>, &'static str>;

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

pub fn valid_tab_id(v: &Value) -> bool {
    matches!(v, Value::String(s) if s.len() >= 2 && s.len() <= 7 && s.starts_with('b') && s[1..].bytes().all(|b| b.is_ascii_digit()) && !s[1..].starts_with('0'))
}

/// An absolute path for a picture: no control character, no `..`, at most 1024 bytes.
pub fn valid_shot_path(v: &Value) -> bool {
    matches!(v, Value::String(s) if lico_os::rooted(s) && s.len() <= 1024 && !s.chars().any(char::is_control) && !s.split(['/', '\\']).any(|p| p == ".." || p == ".") && !s.ends_with(['/', '\\']))
}

pub fn valid(op: &str, request: &Map<String, Value>) -> bool {
    if super::window_ops::WINDOW_NAMES.contains(&op) {
        return super::window_ops::valid(op, request);
    }
    if super::pages_ops::PAGES_NAMES.contains(&op) {
        return super::pages_ops::valid(op, request);
    }
    let allowed: &[&str] = match op {
        "browser.open" => &["op", "v", "id", "url", "local", "search"],
        "browser.list" => &["op", "v", "id"],
        "browser.close" => &["op", "v", "id", "tab"],
        "browser.shot" => &["op", "v", "id", "tab", "path"],
        _ => return false,
    };
    let required: &[&str] = match op {
        "browser.open" => &["url"],
        "browser.close" => &["tab"],
        "browser.shot" => &["tab", "path"],
        _ => &[],
    };
    request.iter().all(|(k, v)| {
        allowed.contains(&k.as_str())
            && match k.as_str() {
                "op" => true,
                "v" => v.as_i64() == Some(1),
                "id" => matches!(v, Value::String(s) if !s.is_empty() && s.len() <= 64),
                "url" => matches!(v, Value::String(s) if !s.is_empty() && s.len() <= lico_browser_view::MAX_URL),
                "local" | "search" => v.is_boolean(),
                "tab" => valid_tab_id(v),
                "path" => valid_shot_path(v),
                _ => false,
            }
    }) && required.iter().all(|k| request.contains_key(*k))
}

/// What `ensure_engine` found out for a new tab.
pub(super) struct Prepared {
    pub absent: Option<Value>,
    pub font_missing: bool,
    pub unpinned: bool,
    /// The engine is being installed (a tab opened with no engine there): the tab says so and is started when the install ends.
    pub installing: bool,
}

pub struct Browser {
    pub(super) hub: Arc<Hub>,
    pub(super) engines: Mutex<[Option<Engine>; 2]>,
    next: Mutex<u32>,
    /// The moment the browser began: the model's clock (milliseconds since it).
    pub(super) epoch: std::time::Instant,
    /// The state directory of the host (the scratch directories and the owner's setting live in it), asked of the host once.
    state_dir: Mutex<Option<PathBuf>>,
    /// What the component asks of the host (one thing: where its state directory is).
    surface: Arc<dyn Surface>,
    /// The version of the program that the engine is told is Lico's (the user agent); the host gives its own, so that a move of the code never changes it.
    version: String,
    /// Where to look for the engine instead of the process's own home (a test gives its own; the product never does).
    at: Option<Where>,
    /// This browser, for the install thread that restarts the tabs that waited for it.
    me: Weak<Browser>,
    /// An install is running (the engines lock is held when it is read or written: two tabs opened together install once).
    installing: Mutex<bool>,
    /// What is fetched (the pinned release; only a test build can have another).
    pub(super) source: Source,
}

impl Browser {
    /// The adapter. `version` is the version of the program (what the user agent says is Lico's); `surface` is the host's side.
    pub fn new(surface: Arc<dyn Surface>, version: &str) -> Arc<Browser> {
        Self::build(None, installer::source_of_process(), surface, version)
    }

    fn build(at: Option<Where>, source: Source, surface: Arc<dyn Surface>, version: &str) -> Arc<Browser> {
        Arc::new_cyclic(|me| Browser {
            hub: Arc::new(Hub::new()),
            engines: Mutex::new([None, None]),
            next: Mutex::new(0),
            epoch: std::time::Instant::now(),
            state_dir: Mutex::new(None),
            surface,
            version: version.to_string(),
            at,
            me: me.clone(),
            installing: Mutex::new(false),
            source,
        })
    }

    #[cfg(test)]
    pub(super) fn looking_in(at: Where, surface: Arc<dyn Surface>, version: &str) -> Arc<Browser> {
        Self::build(Some(at), Source::pinned(), surface, version)
    }

    #[cfg(test)]
    pub(super) fn installing_from(at: Where, source: Source, surface: Arc<dyn Surface>, version: &str) -> Arc<Browser> {
        Self::build(Some(at), source, surface, version)
    }

    pub(super) fn state_dir_of(&self, shared: &Opaque) -> Option<PathBuf> {
        let mut slot = self.state_dir.lock().unwrap();
        if slot.is_none() {
            *slot = self.surface.state_dir(shared);
        }
        slot.clone()
    }

    fn absent_fields(dir: &std::path::Path) -> Value {
        json!({"release": RELEASE, "download": ARCHIVE_URL, "archive_sha256": ARCHIVE_SHA256, "engine_sha256": ENGINE_SHA256, "directory": dir.to_string_lossy(), "put": "take the file moli out of the archive's folder and put it in the directory", "engine": pack::label()})
    }

    /// Makes sure the engine of class `index` runs (starting it, or replacing one that ended by itself: the restart), and says what a new tab of it must know. An engine that
    /// is not installed is not an error: the tab is shown in the `absent` phase.
    pub(super) fn ensure_engine(&self, engines: &mut [Option<Engine>; 2], shared: &Opaque, index: usize, may_install: bool) -> Result<Prepared, &'static str> {
        let local = index == 1;
        let state_dir = self.state_dir_of(shared).ok_or("engine_failed")?;
        if engines[index].as_ref().is_some_and(Engine::finished) {
            if let Some(old) = engines[index].take() {
                old.reap();
            }
        }
        let mut prepared = Prepared { absent: None, font_missing: false, unpinned: false, installing: false };
        if engines[index].is_none() {
            let at = match &self.at {
                Some(at) => Where { state_dir: state_dir.clone(), ..at.clone() },
                None => Where::of_process(state_dir.clone()).ok_or("engine_failed")?,
            };
            match engine::locate(&at, &engine::Pins { engine: &self.source.engine_sha256 }) {
                Ok(located) => {
                    let font = fonts::find_on_this_machine();
                    prepared.font_missing = font.is_none();
                    let release = if located.unpinned { "unpinned".to_string() } else { RELEASE.trim_start_matches('v').to_string() };
                    let setup = Setup { epoch: self.epoch, index, local, located, font_dir: font, state_dir, hub: self.hub.clone(), lico_version: self.version.clone(), release };
                    match supervisor::start(setup) {
                        Ok(e) => engines[index] = Some(e),
                        Err(e) => return Err(e.0),
                    }
                }
                Err(Problem::Absent { dir }) => {
                    if cfg!(windows) {
                        return Err("option_unavailable"); // pinned Linux moli engine is not available on Windows; use `browser own`
                    }
                    if may_install && !engine::auto_install_off(&at.state_dir) {
                        if !self.begin_install(shared, at.clone()) {
                            return Err("engine_failed");
                        }
                        prepared.installing = true;
                    } else {
                        prepared.absent = Some(Self::absent_fields(&dir));
                    }
                }
                Err(Problem::Unsafe(_)) => return Err("engine_unsafe"),
                Err(Problem::Mismatch) => return Err("engine_not_pinned"),
                Err(Problem::Setting(_)) => return Err("engine_setting"),
                Err(Problem::Io(_)) => return Err("engine_unreadable"),
            }
        } else if self.font_known_missing() {
            prepared.font_missing = true;
        }
        prepared.unpinned = engines[index].as_ref().is_some_and(|e| e.unpinned);
        Ok(prepared)
    }

    /// A new model for a tab of class `index`, shown at `area`, with what the engine's state says about it (absent, unpinned, no font, local) and the address typed.
    pub(super) fn new_tab(prepared: &Prepared, source: &Source, local: bool, area: (u32, u32), url: &str) -> Tab {
        let mut tab = Tab::new();
        tab.show(area, 0);
        let _ = tab.submit_address(url); // first: an absent engine ends the tab's ability to take an address, but the address typed stays
        if prepared.absent.is_some() {
            tab.engine_event(EngineEvent::Missing { expected_sha256: ENGINE_SHA256.to_string(), release: RELEASE.to_string() });
        }
        if prepared.installing {
            tab.engine_event(Self::installing_event(source));
        }
        if prepared.unpinned {
            tab.engine_event(EngineEvent::UnpinnedEngine);
        }
        if prepared.font_missing {
            tab.engine_event(EngineEvent::NoFontFound);
        }
        if local {
            tab.engine_event(EngineEvent::LocalTab);
        }
        tab
    }

    fn open(&self, shared: &Opaque, request: &Map<String, Value>) -> Reply {
        let typed = request.get("url").and_then(Value::as_str).unwrap_or("");
        let local = request.get("local").and_then(Value::as_bool).unwrap_or(false);
        let search = request.get("search").and_then(Value::as_bool).unwrap_or(false);
        // the command line is strict and says `bad_request`; the window that searches (M22-P05b) is told why
        let url = self.address_for(shared, typed, search, local).map_err(|e| if search { e } else { "bad_request" })?;
        self.open_url(shared, &url, local)
    }

    /// Opens a tab on an address that is already an address (what the typed text became, or a remembered page).
    pub(super) fn open_url(&self, shared: &Opaque, url: &str, local: bool) -> Reply {
        let index = local as usize;
        let mut engines = self.engines.lock().unwrap();
        if self.hub.tabs.lock().unwrap().len() >= MAX_TABS {
            return Err("tab_limit");
        }
        let id = {
            let mut n = self.next.lock().unwrap();
            *n += 1;
            format!("b{n}")
        };
        let prepared = self.ensure_engine(&mut engines, shared, index, true)?;
        let tab = Self::new_tab(&prepared, &self.source, local, DEFAULT_AREA, url);
        self.hub.tabs.lock().unwrap().push(Entry::new(id.clone(), tab, index, local));
        let mut reply = obj(json!({"tab": id, "phase": Self::phase_word(&prepared), "local": local, "unpinned": prepared.unpinned}));
        if prepared.installing {
            reply.extend(obj(json!({"size_mb": pack::size_mb(), "source": installer::host_of(&self.source.url), "sha256_start": pack::hash12(&self.source.archive_sha256)})));
        }
        match prepared.absent {
            Some(fields) => reply.extend(obj(fields)),
            None if prepared.installing => {} // the install thread opens the page when it has the engine
            None => {
                if let Some(e) = &engines[index] {
                    let _ = e.tx.send(Cmd::Open(id));
                }
            }
        }
        Ok(reply)
    }

    pub(super) fn phase_word(prepared: &Prepared) -> &'static str {
        if prepared.absent.is_some() {
            "absent"
        } else if prepared.installing {
            "installing"
        } else {
            "starting"
        }
    }

    fn installing_event(source: &Source) -> EngineEvent {
        EngineEvent::Installing { size_mb: pack::size_mb(), source: installer::host_of(&source.url), hash12: pack::hash12(&source.archive_sha256).to_string() }
    }

    /// Starts the install on its own thread unless one runs (the caller holds the engines lock). False: the thread could not be made.
    fn begin_install(&self, shared: &Opaque, at: Where) -> bool {
        let mut running = self.installing.lock().unwrap();
        if *running {
            return true;
        }
        let Some(me) = self.me.upgrade() else { return false };
        let (shared, source) = (shared.clone(), self.source.clone());
        let spawned = std::thread::Builder::new().name("lico-install".into()).spawn(move || {
            let result = installer::install(&at, &source);
            me.finish_install(&shared, result);
        });
        *running = spawned.is_ok();
        spawned.is_ok()
    }

    /// The install ended: the tabs that waited are started, or told why not. Woken watchers see it at once (no timer).
    fn finish_install(&self, shared: &Opaque, result: Result<(), Failure>) {
        let mut engines = self.engines.lock().unwrap();
        *self.installing.lock().unwrap() = false;
        let waiting: Vec<(String, usize)> = self.hub.tabs.lock().unwrap().iter().filter(|e| matches!(e.tab.phase(), Phase::Installing { .. })).map(|e| (e.id.clone(), e.engine)).collect();
        for (id, index) in waiting {
            let failure = match &result {
                Err(f) => Some(f.clone()),
                Ok(()) => match self.ensure_engine(&mut engines, shared, index, false) {
                    Ok(p) if p.absent.is_none() => None,
                    Ok(_) => Some(Failure::Cannot("the engine is not there after the install")),
                    Err(code) => Some(Failure::Other(format!("the engine could not be started: {code}"))),
                },
            };
            let mut tabs = self.hub.tabs.lock().unwrap();
            let Some(entry) = tabs.iter_mut().find(|e| e.id == id) else { continue };
            match failure {
                None => {
                    entry.tab.engine_event(EngineEvent::Starting);
                    if let Some(e) = &engines[index] {
                        let _ = e.tx.send(Cmd::Open(id.clone()));
                    }
                }
                Some(f) => {
                    entry.tab.engine_event(EngineEvent::InstallFailed { why: f.text(), security: f.security(), expected_sha256: ENGINE_SHA256.to_string(), release: RELEASE.to_string() });
                }
            }
            self.hub.touch(entry);
        }
        self.hub.changed.notify_all();
    }

    fn font_known_missing(&self) -> bool {
        fonts::find_on_this_machine().is_none()
    }

    pub(super) fn row(entry: &Entry) -> Value {
        let (w, h) = entry.tab.viewport();
        let mut row = obj(json!({
            "tab": entry.id, "url": entry.tab.url(), "title": entry.tab.title(), "loading": entry.tab.loading(), "local": entry.local,
            "viewport": [w, h], "viewport_capped": entry.tab.viewport_capped(), "has_frame": entry.tab.kept_bytes() > 0, "dropped_frames": entry.tab.dropped_frames(),
            "no_font": entry.tab.no_font(), "unpinned": entry.tab.unpinned(), "frame_seq": entry.tab.frame_seq(), "shown": entry.tab.shown(),
        }));
        match entry.tab.phase() {
            Phase::Starting => row.insert("phase".into(), json!("starting")),
            Phase::Ready => row.insert("phase".into(), json!("ready")),
            Phase::Loading => row.insert("phase".into(), json!("loading")),
            Phase::Absent { expected_sha256, release } => {
                row.insert("expected_sha256".into(), json!(expected_sha256));
                row.insert("release".into(), json!(release));
                row.insert("download".into(), json!(ARCHIVE_URL));
                row.insert("phase".into(), json!("absent"))
            }
            Phase::Installing { size_mb, source, hash12 } => {
                row.insert("size_mb".into(), json!(size_mb));
                row.insert("source".into(), json!(source));
                row.insert("sha256_start".into(), json!(hash12));
                row.insert("phase".into(), json!("installing"))
            }
            Phase::Failed(why) => {
                row.insert("reason".into(), json!(why));
                row.insert("phase".into(), json!("failed"))
            }
        };
        if let Some(n) = entry.tab.notice() {
            row.insert("notice".into(), json!(n));
        }
        Value::Object(row)
    }

    fn list(&self) -> Reply {
        let engines = self.engines.lock().unwrap();
        let tabs: Vec<Value> = self.hub.tabs.lock().unwrap().iter().map(Self::row).collect();
        let status: Vec<Value> = engines
            .iter()
            .enumerate()
            .map(|(i, e)| json!({"local": i == 1, "running": e.as_ref().is_some_and(|e| !e.finished()), "unpinned": e.as_ref().is_some_and(|e| e.unpinned), "socket_password": false, "guard_accepted": e.as_ref().map(|e| e.guard.lock().unwrap().0).unwrap_or(0), "guard_refused": e.as_ref().map(|e| e.guard.lock().unwrap().1).unwrap_or(0), "reported": e.as_ref().map(|e| e.reported.lock().unwrap().clone()).unwrap_or_default()}))
            .collect();
        Ok(obj(json!({"tabs": tabs, "engines": status, "engine": pack::label(), "max_tabs": MAX_TABS})))
    }

    fn close(&self, request: &Map<String, Value>) -> Reply {
        let id = request.get("tab").and_then(Value::as_str).unwrap_or("");
        let mut engines = self.engines.lock().unwrap();
        let (entry, left) = {
            let mut tabs = self.hub.tabs.lock().unwrap();
            let at = tabs.iter().position(|e| e.id == id).ok_or("unknown_tab")?;
            let entry = tabs.remove(at);
            let left = tabs.iter().filter(|e| e.engine == entry.engine).count();
            (entry, left)
        };
        let mut stopped = false;
        if let Some(engine) = engines[entry.engine].as_ref() {
            if let Some(target) = &entry.target {
                let _ = engine.tx.send(Cmd::Close(target.clone()));
            }
            if left == 0 || engine.finished() {
                if let Some(engine) = engines[entry.engine].take() {
                    engine.end();
                    stopped = true;
                }
            }
        }
        self.hub.changed.notify_all(); // a watch of this tab is released
        Ok(obj(json!({"closed": id, "engine_stopped": stopped})))
    }

    fn shot(&self, request: &Map<String, Value>) -> Reply {
        let id = request.get("tab").and_then(Value::as_str).unwrap_or("");
        let path = request.get("path").and_then(Value::as_str).unwrap_or("");
        let end = Instant::now() + SHOT_WAIT;
        let image = loop {
            {
                let mut tabs = self.hub.tabs.lock().unwrap();
                let entry = tabs.iter_mut().find(|e| e.id == id).ok_or("unknown_tab")?;
                if matches!(entry.tab.phase(), Phase::Absent { .. } | Phase::Failed(_)) {
                    return Err("no_frame");
                }
                if let Some(img) = entry.tab.paint() {
                    break img.clone();
                }
            }
            if Instant::now() >= end {
                return Err("no_frame");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        write_png(path, &image).map(|(w, h)| obj(json!({"tab": id, "path": path, "width": w, "height": h})))
    }

    pub fn stop(&self) {
        let mut engines = self.engines.lock().unwrap();
        for slot in engines.iter_mut() {
            if let Some(e) = slot.take() {
                e.end();
            }
        }
        self.hub.tabs.lock().unwrap().clear();
        self.hub.changed.notify_all(); // every watch is released
    }
}

/// Writes `image` as a PNG to a new file (mode 0600, never over an existing file); returns its size.
fn write_png(path: &str, image: &lico_frame::Image) -> Result<(u32, u32), &'static str> {
    use lico_os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => "exists",
        std::io::ErrorKind::NotFound => "bad_request",
        _ => "write_failed",
    })?;
    let mut sink = std::io::BufWriter::new(file);
    let done = (|| -> std::io::Result<()> {
        let mut enc = lico_png::PngEncoder::new(&mut sink, image.width, image.height)?;
        let mut row = Vec::with_capacity(image.width as usize * 3);
        for line in image.pixels.chunks(image.width as usize) {
            row.clear();
            for p in line {
                row.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
            }
            enc.push_row(&row)?;
        }
        enc.finish()?;
        sink.flush()
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(path);
        return Err("write_failed");
    }
    Ok((image.width, image.height))
}

impl Ops for Browser {
    fn names(&self) -> &'static [&'static str] {
        &NAMES
    }
    fn valid(&self, op: &str, request: &Map<String, Value>) -> bool {
        valid(op, request)
    }
    fn call(&self, shared: &Opaque, op: &str, request: &Map<String, Value>) -> Reply {
        match op {
            "browser.open" => self.open(shared, request),
            "browser.list" => self.list(),
            "browser.close" => self.close(request),
            "browser.shot" => self.shot(request),
            "browser.show" => self.show(request),
            "browser.resize" => self.resize(request),
            "browser.hide" => self.hide(request),
            "browser.go" => self.go(shared, request),
            "browser.nav" => self.nav(request),
            "browser.watch" => self.watch(request),
            "browser.input" => self.input(request),
            "browser.reopen" => self.reopen(shared),
            "browser.forget" => self.forget(shared),
            _ => Err("unknown_op"),
        }
    }
    fn stop(&self) {
        Browser::stop(self)
    }
}

#[cfg(test)]
#[path = "../../../tests/components/browser/unit/ops_tests.rs"]
pub(super) mod tests;
