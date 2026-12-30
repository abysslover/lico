use super::*;

#[test]
fn the_vectors_of_rfc_4648() {
    for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
        assert_eq!(encode(plain.as_bytes()), coded, "{plain:?}");
    }
}

#[test]
fn every_byte_value_and_every_length_modulo_three() {
    let all: Vec<u8> = (0..=255u8).collect();
    let coded = encode(&all);
    assert_eq!(coded.len(), 344);
    assert!(coded.starts_with("AAECAwQFBgcICQoL") && coded.ends_with("/P3+/w=="), "{coded}");
    let tail = |n: usize| encode(&all[..n]).chars().rev().take(2).collect::<String>();
    assert_eq!((tail(253).as_str(), tail(254).as_str(), tail(255).as_str()), ("==", "=0", "+3")); // 1, 2 and 0 bytes in the last group
}
