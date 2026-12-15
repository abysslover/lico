//! Thin host adapter over `lico_screen::pasted`.

use lico_core::core::{Reply, Shared};
use lico_core::program::Picture;

pub use lico_screen::pasted::{base64, prepare, valid_name, with_cleanup_many};

pub fn slot(shared: &Shared) -> Reply {
    lico_screen::pasted::slot(&shared.cfg.handoff_dir)
}

pub fn with_cleanup<R>(shared: &Shared, attachment: Option<&str>, run: impl FnOnce(Option<&str>) -> R) -> R {
    lico_screen::pasted::with_cleanup(&shared.cfg.handoff_dir, attachment, run)
}

pub fn take(shared: &Shared, attachment: Option<&str>, supported: bool) -> Result<Option<Picture>, &'static str> {
    lico_screen::pasted::take(&shared.cfg.handoff_dir, attachment, supported)
        .map(|o| o.map(|p| Picture { mime: p.mime, size: p.size, base64: p.base64 }))
}

pub fn echo(text: &str, picture: Option<&Picture>) -> String {
    let pic = picture.map(|p| lico_screen::pasted::Picture { mime: p.mime, size: p.size, base64: String::new() });
    lico_screen::pasted::echo(text, pic.as_ref())
}

pub fn echo_many(text: &str, pictures: &[Picture]) -> String {
    let pics: Vec<lico_screen::pasted::Picture> = pictures.iter().map(|p| lico_screen::pasted::Picture { mime: p.mime, size: p.size, base64: String::new() }).collect();
    lico_screen::pasted::echo_many(text, &pics)
}
