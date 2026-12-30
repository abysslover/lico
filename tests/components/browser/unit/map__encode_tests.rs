use super::*;
use lico_util::base64::base64_encode;

#[test]
fn base64_encode_meets_the_standard_vectors_and_round_trips() {
    for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
        assert_eq!(base64_encode(plain.as_bytes()), coded);
    }
    let all: Vec<u8> = (0..=255u8).collect();
    assert_eq!(base64_decode(&base64_encode(&all)).unwrap(), all, "every byte value survives");
    assert_eq!(base64_encode(&[0xfb, 0xff, 0xbf]), "+/+/");
}
