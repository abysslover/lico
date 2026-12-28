//! What a test of a record reader needs from this component (feature `testing`): the frames of the real `zstd` program (`fixtures/`, made by `make-zstd-fixtures` of `tests/stage`), the manifest that says
//! what each decodes to, and builders of frames written by hand as the format says. Never a file of the owner's.

macro_rules! fixtures {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../fixtures/", $name, ".zst")) as &[u8])),*]
    };
}

/// The names and the frames of the real program.
pub const FIXTURES: &[(&str, &[u8])] = fixtures![
    "codex_2000", "codex_400", "codex_one", "codex_part_a", "codex_part_b", "codex_part_c", "lines_1", "lines_19", "lines_3", "lines_3_nocheck", "lines_3_stream", "lines_9", "lines_fast5", "mixed_3",
    "noise_20k", "period7_210k", "run_300k", "tiny_10", "tiny_100", "tiny_1000", "trim_6m", "window_128m", "window_16m", "window_8m", "with_dictionary",
];

/// One line for each fixture: `name length sha256 how`; the length and the SHA-256 are of the plain bytes the frames decode to, computed by the generator and not by this decoder.
pub const MANIFEST: &str = include_str!("../fixtures/manifest.txt");

/// The frames of the real program with this name.
pub fn fixture(name: &str) -> &'static [u8] {
    FIXTURES.iter().find(|(known, _)| *known == name).map(|(_, bytes)| *bytes).unwrap_or_else(|| panic!("no fixture {name}"))
}

/// What the generator says the frames of `name` decode to: the length and the SHA-256 in hexadecimal.
pub fn made_of(name: &str) -> (usize, String) {
    let line = MANIFEST.lines().find(|line| line.split(' ').next() == Some(name)).unwrap_or_else(|| panic!("no line for {name}"));
    let mut parts = line.split(' ').skip(1);
    (parts.next().unwrap().parse().unwrap(), parts.next().unwrap().to_string())
}

/// The data as one frame of raw blocks: a single segment whose window is the content, no checksum.
pub fn raw_frame(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd, 0xa0];
    out.extend((data.len() as u32).to_le_bytes());
    let mut chunks = data.chunks(128 * 1024).peekable();
    if chunks.peek().is_none() {
        out.extend([1, 0, 0]);
    }
    while let Some(chunk) = chunks.next() {
        let header = ((chunk.len() as u32) << 3) | u32::from(chunks.peek().is_none());
        out.extend(&header.to_le_bytes()[..3]);
        out.extend(chunk);
    }
    out
}

/// A skippable frame (magic `0x184D2A50`) that holds `payload`.
pub fn skippable(payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x50, 0x2a, 0x4d, 0x18];
    out.extend((payload.len() as u32).to_le_bytes());
    out.extend(payload);
    out
}

/// A frame whose header names a dictionary (id 7), which the reader was not given.
pub fn needs_a_dictionary() -> Vec<u8> {
    vec![0x28, 0xb5, 0x2f, 0xfd, 0x21, 0x07, 0x00, 0x01, 0x00, 0x00]
}

/// `{"a":1}\n{"b":2}\n` as the system program writes it with `zstd -3 -C`: one frame with a checksum, the checksum being the last four bytes.
pub const WITH_CHECKSUM: [u8; 29] = [
    0x28, 0xb5, 0x2f, 0xfd, 0x04, 0x58, 0x81, 0x00, 0x00, 0x7b, 0x22, 0x61, 0x22, 0x3a, 0x31, 0x7d, 0x0a, 0x7b, 0x22, 0x62, 0x22, 0x3a, 0x32, 0x7d, 0x0a, 0x13, 0x47, 0x4c, 0x48,
];
