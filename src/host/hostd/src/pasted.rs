//! Thin hostd adapter over `lico_screen::pasted`.

use crate::core::Shared;

pub use lico_screen::pasted::{base64, prepare, valid_name};

pub fn slot(shared: &Shared) -> crate::core::Reply {
    lico_screen::pasted::slot(&shared.cfg.handoff_dir)
}

pub fn with_cleanup<R>(shared: &Shared, attachment: Option<&str>, run: impl FnOnce(Option<&str>) -> R) -> R {
    lico_screen::pasted::with_cleanup(&shared.cfg.handoff_dir, attachment, run)
}

pub fn take(shared: &Shared, attachment: Option<&str>, supported: bool) -> Result<Option<crate::program::Picture>, &'static str> {
    lico_screen::pasted::take(&shared.cfg.handoff_dir, attachment, supported)
        .map(|o| o.map(|p| lico_core::program::Picture { size: p.size, base64: p.base64 }))
}

pub fn echo(text: &str, picture: Option<&crate::program::Picture>) -> String {
    let pic = picture.map(|p| lico_screen::pasted::Picture { size: p.size, base64: String::new() });
    lico_screen::pasted::echo(text, pic.as_ref())
}
