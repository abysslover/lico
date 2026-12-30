//! The font directory for Korean (mail 147 item 6): the first directory of a short fixed list that exists and holds a Korean font by name. No recursion, no `HOME` fonts.

use std::path::{Path, PathBuf};

/// System directories that usually hold a Korean font, in the order they are tried.
pub const DIRS: [&str; 5] = ["/usr/share/fonts/truetype/nanum", "/usr/share/fonts/truetype/noto", "/usr/share/fonts/opentype/noto", "/usr/share/fonts/truetype/unfonts-core", "/usr/share/fonts/truetype/baekmuk"];

/// Whether a file name is that of a font with Korean letters: Nanum, Baekmuk, Noto CJK, or the Un families.
pub fn is_korean_font(file_name: &str) -> bool {
    let n = file_name.to_ascii_lowercase();
    let font = n.ends_with(".ttf") || n.ends_with(".otf") || n.ends_with(".ttc");
    font && (n.contains("nanum") || n.contains("baekmuk") || (n.contains("noto") && n.contains("cjk")) || ["unbatang", "undotum", "ungraphic", "unpilgia", "unshinmun", "unpen"].iter().any(|u| n.starts_with(u)))
}

/// The first of `dirs` for which `list` gives a Korean font file name (`list` is the directory listing; a test gives its own).
pub fn find(dirs: &[&str], list: &dyn Fn(&Path) -> Vec<String>) -> Option<PathBuf> {
    dirs.iter().map(Path::new).find(|d| list(d).iter().any(|n| is_korean_font(n))).map(Path::to_path_buf)
}

/// The system's own directories, read once (not recursively).
pub fn find_on_this_machine() -> Option<PathBuf> {
    find(&DIRS, &|d| std::fs::read_dir(d).map(|r| r.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default())
}

#[cfg(test)]
#[path = "../../../tests/components/browser/unit/fonts__tests.rs"]
mod tests;
