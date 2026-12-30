//! Which program this is, said the same way wherever a person can look: the window's title, Help > About, `lico --version` and the notice of a host replacement.

/// The commit this executable was built from (see build.rs): short hex, `-dirty` after it when the package had uncommitted changes, or `unknown`.
pub const COMMIT: &str = env!("LICO_BUILT_COMMIT");

/// `NAME VERSION (commit COMMIT, build BUILD)`: the same words for the window (`Lico`) and the command line (`lico`).
fn line_of(name: &str, version: &str, commit: &str, build: &str) -> String {
    format!("{name} {version} (commit {commit}, build {build})")
}

fn title_of(version: &str, commit: &str) -> String {
    format!("Lico {version} (commit {commit})")
}

/// "new build b6e6d218, was 237e404e": both builds by the first eight digits of their ids. A host that had no id, or one that is not hex digits, was
/// built before ids existed: "an older build", never an empty or a made-up id.
fn builds_of(new: &str, old: Option<&str>) -> String {
    let was = old.filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit())).map_or("an older build", |id| &id[..id.len().min(8)]);
    format!("new build {}, was {was}", &new[..new.len().min(8)])
}

/// The identity line of the window: Help > About.
pub fn window_line() -> String {
    line_of("Lico", env!("CARGO_PKG_VERSION"), COMMIT, crate::core::build_id())
}

/// The identity line of the command line: `lico --version`.
pub fn cli_line() -> String {
    line_of("lico", env!("CARGO_PKG_VERSION"), COMMIT, crate::core::build_id())
}

/// The title of the window.
pub fn title() -> String {
    title_of(env!("CARGO_PKG_VERSION"), COMMIT)
}

/// The two builds of a host replacement: this program's, and the id the old host reported (None: it reported none).
pub fn builds(old: Option<&str>) -> String {
    builds_of(crate::core::build_id(), old)
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/ident_tests.rs"]
mod tests;
