//! Makes the frames of `components/zstd/fixtures` with the real `zstd` program, and `manifest.txt` with the size and the SHA-256 of what each decodes to. The plain bytes are always the same;
//! the frames are those of the installed zstd, and another version may pack some of them otherwise.
//!
//! Usage: `make-zstd-fixtures [--out DIR]` (default: `<repo>/components/zstd/fixtures`).

use lico_stage::{repo, Folder};
use lico_xtask::sha256;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const WORDS: &[&str] = &[
    "the", "build", "old", "new", "test", "record", "answer", "question", "about", "conversation", "program", "file", "folder", "window", "session", "reply", "tool", "call", "result", "error",
    "none", "some", "which", "what", "where", "when", "how", "because", "after", "before", "while", "during", "again", "still", "only", "every", "other", "first", "last", "next", "previous",
    "resume", "continue", "start", "stop", "open", "close", "read", "write", "list", "show", "hide", "move", "copy", "paste", "select", "search", "find", "replace", "rename", "delete", "create",
    "update", "remove", "check", "run", "pass", "fail",
];
const ID: &str = "0f3a9c52-1111-4222-8333-444455556666";

/// Exact CPython 3 `random.Random(int_seed)` (MT19937 + `init_by_array` + `_randbelow_with_getrandbits` + `randbytes`).
struct PyRng {
    mt: [u32; 624],
    idx: usize,
}

impl PyRng {
    fn new(mut seed: u64) -> Self {
        let mut key = Vec::new();
        while seed > 0 {
            key.push((seed & 0xFFFF_FFFF) as u32);
            seed >>= 32;
        }
        if key.is_empty() {
            key.push(0);
        }
        let mut mt = [0u32; 624];
        mt[0] = 19_650_218;
        for i in 1..624 {
            mt[i] = 1_812_433_253u32.wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_add(i as u32);
        }
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..624.max(key.len()) {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1_664_525)).wrapping_add(key[j]).wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= 624 {
                mt[0] = mt[623];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
        }
        for _ in 0..623 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1_566_083_941)).wrapping_sub(i as u32);
            i += 1;
            if i >= 624 {
                mt[0] = mt[623];
                i = 1;
            }
        }
        mt[0] = 0x8000_0000;
        Self { mt, idx: 624 }
    }

    fn next_u32(&mut self) -> u32 {
        if self.idx >= 624 {
            for k in 0..624 {
                let y = (self.mt[k] & 0x8000_0000) | (self.mt[(k + 1) % 624] & 0x7FFF_FFFF);
                self.mt[k] = self.mt[(k + 397) % 624] ^ (y >> 1) ^ if y & 1 != 0 { 0x9908_B0DF } else { 0 };
            }
            self.idx = 0;
        }
        let mut y = self.mt[self.idx];
        self.idx += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9D2C_5680;
        y ^= (y << 15) & 0xEFC6_0000;
        y ^= y >> 18;
        y
    }

    fn getrandbits(&mut self, k: u32) -> u32 {
        debug_assert!((1..=32).contains(&k));
        self.next_u32() >> (32 - k)
    }

    fn randbelow(&mut self, n: usize) -> usize {
        let k = 32 - (n as u32).leading_zeros();
        loop {
            let r = self.getrandbits(k) as usize;
            if r < n {
                return r;
            }
        }
    }

    fn randrange(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.randbelow(hi - lo)
    }

    fn choice<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.randbelow(items.len())]
    }

    fn randbytes(&mut self, n: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..(n / 4) {
            out.extend_from_slice(&self.next_u32().to_le_bytes());
        }
        let rem = n % 4;
        if rem != 0 {
            let v = self.next_u32() >> (32 - rem * 8);
            out.extend_from_slice(&v.to_le_bytes()[..rem]);
        }
        out
    }
}

fn lines(seed: u64, size: usize) -> Vec<u8> {
    let mut rng = PyRng::new(seed);
    let mut out = Vec::with_capacity(size + 512);
    let mut n = 0usize;
    while out.len() < size {
        let count = rng.randrange(4, 60);
        let words: Vec<&str> = (0..count).map(|_| *rng.choice(WORDS)).collect();
        let text = words.join(" ");
        let role = *rng.choice(&["user", "assistant"]);
        let ts = format!("2026-11-{:02}T10:{:02}:{:02}Z", 1 + n % 28, n % 60, (n * 7) % 60);
        let line = format!(
            "{{\"timestamp\":\"{ts}\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"{role}\",\"content\":[{{\"type\":\"input_text\",\"text\":\"{text}\"}}],\"n\":{n}}}}}\n"
        );
        out.extend_from_slice(line.as_bytes());
        n += 1;
    }
    out
}

fn meta() -> String {
    format!("{{\"timestamp\":\"2026-11-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"{ID}\",\"cli_version\":\"0.167.0\",\"cwd\":\"/work/proj\",\"originator\":\"codex-tui\"}}}}")
}

fn message(role: &str, kind: &str, text: &str, at: &str) -> String {
    format!("{{\"timestamp\":\"{at}\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"{role}\",\"content\":[{{\"type\":\"{kind}\",\"text\":\"{text}\"}}]}}}}" )
}

fn question(k: usize) -> String {
    message("user", "input_text", &format!("question number {k} about the old build"), "2026-11-01T10:00:00Z")
}

fn answer(k: usize) -> String {
    message("assistant", "output_text", &format!("answer number {k} about the old build"), "2026-11-01T10:00:05Z")
}

fn record(pairs: usize) -> Vec<u8> {
    let mut docs = Vec::with_capacity(1 + pairs * 2);
    docs.push(meta());
    for k in 0..pairs {
        docs.push(question(k));
        docs.push(answer(k));
    }
    let mut out = docs.join("\n").into_bytes();
    out.push(b'\n');
    out
}

fn lines_of(docs: &[String]) -> Vec<u8> {
    let mut out = docs.join("\n").into_bytes();
    out.push(b'\n');
    out
}

fn noise(seed: u64, size: usize) -> Vec<u8> {
    PyRng::new(seed).randbytes(size)
}

fn zstd_compress(work: &Path, data: &[u8], flags: &[&str], stdin: bool, name: &str) -> Vec<u8> {
    if stdin {
        let mut child = Command::new("zstd").args(["-q", "-c"]).args(flags).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("zstd");
        child.stdin.take().unwrap().write_all(data).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "zstd {name}: {}", String::from_utf8_lossy(&out.stderr));
        return out.stdout;
    }
    let tmp = work.join(name);
    std::fs::write(&tmp, data).unwrap();
    let out = Command::new("zstd").args(["-q", "-c"]).args(flags).arg(&tmp).stdout(Stdio::piped()).output().expect("zstd");
    assert!(out.status.success(), "zstd {name}: {}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out_dir: PathBuf = match args.as_slice() {
        [] => repo().join("components/zstd/fixtures"),
        [flag, dir] if flag == "--out" => PathBuf::from(dir),
        _ => {
            eprintln!("usage: make-zstd-fixtures [--out DIR]");
            std::process::exit(1);
        }
    };
    std::fs::create_dir_all(&out_dir).unwrap();

    let text = lines(20_261_201, 150_000);
    let mut mixed = lines(1, 30_000);
    mixed.extend_from_slice(&noise(2, 4_000));
    mixed.extend_from_slice(&vec![b'x'; 50_000]);
    mixed.extend_from_slice(&lines(3, 20_000));
    mixed.extend_from_slice(&noise(4, 3_000));
    mixed.extend_from_slice(&b"y z ".repeat(8_000));
    mixed.extend_from_slice(&lines(5, 20_000));
    let pattern = noise(7, 200);
    let tiny_src = b"{\"a\":1}\n{\"b\":\"two\"}\n{\"c\":[3,4,5]}\n".repeat(40);
    let z12 = vec![b'z'; 12 << 20];
    let plans: Vec<(&str, Vec<u8>, &[&str], bool, &str)> = vec![
        ("lines_fast5", text.clone(), &["--fast=5", "-C"], false, "level -5, checksum, size known"),
        ("lines_1", text.clone(), &["-1", "-C"], false, "level 1, checksum, size known"),
        ("lines_3", text.clone(), &["-3", "-C"], false, "level 3, checksum, size known"),
        ("lines_3_stream", text.clone(), &["-3", "-C"], true, "level 3, checksum, size not known (as Codex writes it)"),
        ("lines_9", text.clone(), &["-9", "-C"], false, "level 9, checksum, size known"),
        ("lines_19", text.clone(), &["-19", "-C"], false, "level 19, checksum, size known"),
        ("lines_3_nocheck", text, &["-3", "--no-check"], true, "level 3, no checksum, size not known"),
        ("mixed_3", mixed, &["-3", "-C"], true, "text, noise and runs, level 3"),
        ("tiny_10", tiny_src[..10].to_vec(), &["-3", "-C"], true, "10 bytes"),
        ("tiny_100", tiny_src[..100].to_vec(), &["-3", "-C"], true, "100 bytes"),
        ("tiny_1000", tiny_src[..1000].to_vec(), &["-3", "-C"], true, "1000 bytes"),
        ("run_300k", vec![b'a'; 300_000], &["-3", "-C"], true, "one byte, 300000 times"),
        ("period7_210k", b"abcdefg".repeat(30_000), &["-3", "-C"], true, "a period of 7 bytes: matches that overlap themselves"),
        ("noise_20k", noise(9, 20_000), &["-3", "-C"], true, "bytes that do not compress: raw blocks"),
        ("codex_2000", record(2000), &["-3", "-C"], true, "a record of Codex of 2000 questions and 2000 answers (4000 sayings), as Codex writes it"),
        ("codex_400", record(400), &["-3", "-C"], true, "a record of Codex of 400 questions and 400 answers"),
        ("codex_one", lines_of(&[meta(), message("user", "input_text", "a secret question", "2026-11-01T10:00:00Z")]), &["-3", "-C"], true, "a record of Codex of one question"),
        ("codex_part_a", lines_of(&[meta(), question(0)]), &["-3", "-C"], true, "the first lines of a record of two pairs, in a frame of their own"),
        ("codex_part_b", lines_of(&[answer(0), question(1)]), &["-3", "-C"], true, "the middle lines of it"),
        ("codex_part_c", lines_of(&[answer(1)]), &["-3", "-C"], true, "the last line of it"),
        ("trim_6m", pattern.repeat(30_000), &["-19", "-C", "--zstd=wlog=17"], true, "6000000 bytes in a window of 128 KiB: the history is cut back many times"),
        ("window_8m", z12.clone(), &["-19", "-C"], false, "12 MiB in a window of 8 MiB (level 19), which is the bound and is decoded"),
        ("window_16m", z12.clone(), &["--ultra", "-22", "-C"], false, "12 MiB in one segment of 16 MiB: a window over the bound"),
        ("window_128m", z12, &["-19", "-C", "--long=27"], true, "a window of 128 MiB"),
    ];
    let work = Folder::new(); // it goes with this program, also when zstd fails
    let mut rows = Vec::new();
    for (name, data, flags, stdin, how) in plans {
        let framed = zstd_compress(work.path(), &data, flags, stdin, name);
        std::fs::write(out_dir.join(format!("{name}.zst")), framed).unwrap();
        rows.push(format!("{name} {} {} {how}", data.len(), sha256::hex(&data)));
    }

    let sample_paths: Vec<PathBuf> = (0..300)
        .map(|k| {
            let p = work.join(&format!("s{k}"));
            std::fs::write(&p, lines(100 + k, 1200)).unwrap();
            p
        })
        .collect();
    let dict_path = work.join("dict");
    let train = Command::new("zstd").args(["-q", "--train"]).args(&sample_paths).arg("-o").arg(&dict_path).arg("--maxdict=2048").stderr(Stdio::null()).status().expect("zstd --train");
    assert!(train.success());
    let dict_data = lines(999, 3000);
    let mut child = Command::new("zstd").args(["-q", "-c", "-3", "-C", "-D"]).arg(&dict_path).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("zstd -D");
    child.stdin.take().unwrap().write_all(&dict_data).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    std::fs::write(out_dir.join("with_dictionary.zst"), out.stdout).unwrap();
    rows.push(format!("with_dictionary {} {} a frame made with a dictionary of a few KB (the reader has none)", dict_data.len(), sha256::hex(&dict_data)));

    let manifest = format!("{}\n", rows.join("\n"));
    std::fs::write(out_dir.join("manifest.txt"), &manifest).unwrap();
    print!("{manifest}");
}
