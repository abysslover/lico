//! Host port trait decoupling `lico-calls` from `lico-host` (`notify`, `folders`, `accounts`/`claude_home`, `pasted`).

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use lico_core::core::{Reply, Shared};
use lico_core::program::Picture;
use lico_driver::InputImage;

/// Result of resolving inline `[image_NNNNNNNN]` tokens in a person's input before dispatch.
#[derive(Clone, Debug, Default)]
pub struct ResolvedImages {
    /// Wire text with `[image_NNNNNNNN]` expanded inline to `[image_NNNNNNNN: /abs/path/...]` (`None` if unchanged).
    pub wire_text: Option<String>,
    /// Optional inline images for `local` sessions with `vision == true` (downscaled in RAM only, never mutating disk).
    pub local_images: Vec<InputImage>,
}

/// Host-supplied callbacks for approval notifications, session folder rename, Claude account home resolution, and pasted image attachments.
pub trait CallsHost: Send + Sync {
    fn on_approval_needed(&self, shared: &Shared, session_id: &str, name: Option<&str>, cwd: Option<&str>);
    /// Whether sessions may send to and read one another with no question to the person (the setting `agent_talk`, M31-P07j).
    fn talk_allowed(&self, _shared: &Shared) -> bool {
        false
    }
    fn rename_session(&self, shared: &Shared, session: &str, name: &str) -> Reply;
    fn claude_home(&self, shared: &Shared, account: Option<&str>) -> Option<PathBuf>;
    fn pasted_take(&self, shared: &Shared, attachment: Option<&str>, supported: bool) -> Result<Option<Picture>, &'static str>;
    fn pasted_echo(&self, text: &str, picture: Option<&Picture>) -> String;
    fn pasted_echo_many(&self, text: &str, pictures: &[Picture]) -> String {
        match pictures {
            [] => text.to_string(),
            [one] => self.pasted_echo(text, Some(one)),
            many => {
                let total: u64 = many.iter().map(|p| p.size).sum();
                format!("[{} pictures, {} KiB] {text}", many.len(), ((total + 512) / 1024).max(1))
            }
        }
    }
    /// Resolves `[image_NNNNNNNN]` tokens in a person's input against the session's image store (local or SSH).
    fn resolve_image_tokens(&self, _shared: &Shared, _session: &str, _text: &str) -> ResolvedImages {
        ResolvedImages::default()
    }
}

struct DefaultHost;

impl CallsHost for DefaultHost {
    fn on_approval_needed(&self, _shared: &Shared, _session_id: &str, _name: Option<&str>, _cwd: Option<&str>) {}

    fn rename_session(&self, _shared: &Shared, _session: &str, _name: &str) -> Reply {
        Err("unavailable")
    }

    fn claude_home(&self, _shared: &Shared, _account: Option<&str>) -> Option<PathBuf> {
        None
    }

    fn pasted_take(&self, _shared: &Shared, attachment: Option<&str>, supported: bool) -> Result<Option<Picture>, &'static str> {
        match attachment {
            None => Ok(None),
            Some(_) if !supported => Err("option_unavailable"),
            Some(_) => Err("bad_request"),
        }
    }

    fn pasted_echo(&self, text: &str, _picture: Option<&Picture>) -> String {
        text.to_string()
    }
}

static HOST: OnceLock<Arc<dyn CallsHost>> = OnceLock::new();

/// Registers the host implementation once at startup.
pub fn register_host(host: Arc<dyn CallsHost>) {
    let _ = HOST.set(host);
}

#[cfg(any(test, feature = "testing"))]
thread_local! {
    static HOST_OVERRIDE: std::cell::RefCell<Option<Arc<dyn CallsHost>>> = const { std::cell::RefCell::new(None) };
}

/// Thread-local override for isolated tests.
#[cfg(any(test, feature = "testing"))]
pub fn with_host<R>(host: Arc<dyn CallsHost>, body: impl FnOnce() -> R) -> R {
    struct Reset(Option<Arc<dyn CallsHost>>);
    impl Drop for Reset {
        fn drop(&mut self) {
            HOST_OVERRIDE.with(|o| *o.borrow_mut() = self.0.take());
        }
    }
    let prev = HOST_OVERRIDE.with(|o| o.borrow_mut().replace(host));
    let _reset = Reset(prev);
    body()
}

pub(crate) fn host() -> Arc<dyn CallsHost> {
    #[cfg(any(test, feature = "testing"))]
    if let Some(h) = HOST_OVERRIDE.with(|o| o.borrow().clone()) {
        return h;
    }
    static DEFAULT: OnceLock<Arc<dyn CallsHost>> = OnceLock::new();
    HOST.get()
        .cloned()
        .unwrap_or_else(|| DEFAULT.get_or_init(|| Arc::new(DefaultHost)).clone())
}
