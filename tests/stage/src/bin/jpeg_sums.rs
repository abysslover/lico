//! `jpeg-sums FILE...`: the table `EXPECTED` of `components/frame/tests/jpeg.rs`, a row a file, for `components/frame/tests/fixtures/make_jpeg_fixtures.sh`. Needs `djpeg`.
//! The reference decode is libjpeg's: the accurate integer IDCT and plain (box) chroma upsampling; the sum is FNV-1a over the pixels as 0xAARRGGBB, row after row.

use std::path::Path;
use std::process::{Command, Stdio};

/// Width, height and the pixels of a binary PGM or PPM of `djpeg`: three lines of header, then a byte or three a pixel.
fn pixels(pnm: &[u8]) -> (usize, usize, Vec<u32>) {
    let mut parts = pnm.splitn(4, |b| *b == b'\n');
    let mut line = || std::str::from_utf8(parts.next().unwrap()).unwrap().to_string();
    let (magic, size, most) = (line(), line(), line());
    let (w, h) = size.split_once(' ').unwrap();
    let (w, h) = (w.parse::<usize>().unwrap(), h.parse::<usize>().unwrap());
    assert!(["P5", "P6"].contains(&magic.as_str()) && most == "255", "{magic} {most}");
    let samples = if magic == "P5" { 1 } else { 3 };
    let data = parts.next().unwrap();
    assert_eq!(data.len(), w * h * samples);
    let pixel = |p: &[u8]| 0xFF00_0000 | u32::from(p[0]) << 16 | u32::from(p[samples / 2]) << 8 | u32::from(p[samples - 1]);
    (w, h, data.chunks(samples).map(pixel).collect())
}

fn main() {
    println!("const EXPECTED: &[(&str, u32, u32, u64)] = &[");
    for file in std::env::args().skip(1) {
        let done = Command::new("djpeg").args(["-dct", "int", "-nosmooth", "-pnm", &file]).stderr(Stdio::inherit()).output().expect("djpeg");
        assert!(done.status.success(), "djpeg {file}");
        let (w, h, all) = pixels(&done.stdout);
        let sum = all.iter().fold(0xcbf2_9ce4_8422_2325_u64, |sum, p| (sum ^ u64::from(*p)).wrapping_mul(0x100_0000_01b3));
        println!("    (\"{}\", {w}, {h}, 0x{sum:016x}),", Path::new(&file).file_stem().unwrap().to_str().unwrap());
    }
    println!("];");
}
