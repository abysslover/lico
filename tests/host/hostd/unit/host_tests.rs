use super::wanted_http_port;

#[test]
fn http_port_parses_zero_auto_port_and_invalid() {
    assert_eq!(wanted_http_port("0"), Ok(None));
    assert_eq!(wanted_http_port("auto"), Ok(Some(0)));
    assert_eq!(wanted_http_port("8080"), Ok(Some(8080)));
    assert!(wanted_http_port("not-a-port").is_err());
}
