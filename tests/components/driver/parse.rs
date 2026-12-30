//! The contract of what a person may type as the place of a local model: a loopback address with a port, and one of two wire formats. Through the public names only.

use lico_driver::{parse_api, parse_endpoint, Api};

#[test]
fn an_endpoint_is_a_loopback_address_with_a_port_from_1_to_65535_and_nothing_else() {
    for ok in ["127.0.0.1:11434", "127.0.0.1:1", "127.8.9.10:65535", "[::1]:8080"] {
        let addr = parse_endpoint(ok).unwrap_or_else(|| panic!("{ok}"));
        assert!(addr.ip().is_loopback() && addr.port() != 0, "{ok}");
    }
    for bad in ["", "localhost:11434", "0.0.0.0:80", "192.168.1.5:80", "8.8.8.8:443", "[::]:80", "127.0.0.1", "127.0.0.1:0", "127.0.0.1:70000", " 127.0.0.1:80", "127.0.0.1:80 ", "http://127.0.0.1:80", "\u{ff11}27.0.0.1:80", &"1".repeat(80)] {
        assert!(parse_endpoint(bad).is_none(), "{bad:?}");
    }
}

#[test]
fn a_wire_format_is_named_in_lower_case_and_the_name_goes_back_to_the_format() {
    for api in [Api::OpenAi, Api::Ollama] {
        assert_eq!(parse_api(api.word()), Some(api));
    }
    assert_eq!((Api::OpenAi.word(), Api::Ollama.word()), ("openai", "ollama"));
    assert_eq!((parse_api("OpenAI"), parse_api("Ollama"), parse_api(""), parse_api("openai ")), (None, None, None, None));
}
