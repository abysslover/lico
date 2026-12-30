use super::*;

#[test]
fn the_proof_of_a_line_is_the_same_for_ever() {
    assert_eq!([&b""[..], b"a", b"foobar"].map(|bytes| summed(START, bytes)), [START, 0xAF63_DC4C_8601_EC8C, 0x8594_4171_F739_67E8], "FNV-1a as it is published");
    let line = Line { seq: 7, saying: 3, at: 1_700_000_000, person: true, between: false, text: "대화 one".into() };
    assert_eq!(of("claude:a", &line) as u64, 0xAE7058AC7E85D5DB);
    assert_eq!(whose(of("claude:a", &line), [3, 7, 1_700_000_000, 1, 0, 10]), of_handle("claude:a"));
}
