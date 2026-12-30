//! Base64 of our own (RFC 4648, the standard alphabet, with `=` padding), for the picture block of a message to Claude (plan M02-P04, S05a).
//!
//! No crate is added for it. The output is built once, at its final size, so a 3 MiB picture costs one 4 MiB string and no copy.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The base64 text of `data`: 4 characters for each 3 bytes, the last group padded with `=`.
pub fn encode(data: &[u8]) -> String {
    let mut out = Vec::with_capacity(data.len().div_ceil(3) * 4);
    for group in data.chunks(3) {
        let (a, b, c) = (group[0] as u32, *group.get(1).unwrap_or(&0) as u32, *group.get(2).unwrap_or(&0) as u32);
        let bits = (a << 16) | (b << 8) | c;
        out.push(ALPHABET[(bits >> 18) as usize & 63]);
        out.push(ALPHABET[(bits >> 12) as usize & 63]);
        out.push(if group.len() > 1 { ALPHABET[(bits >> 6) as usize & 63] } else { b'=' });
        out.push(if group.len() > 2 { ALPHABET[bits as usize & 63] } else { b'=' });
    }
    String::from_utf8(out).expect("the alphabet is ASCII")
}

#[cfg(test)]
#[path = "../../../../tests/components/screen/unit/pasted/base64__tests.rs"]
mod tests;
