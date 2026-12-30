use super::*;

#[test]
fn the_output_is_read_by_its_marker_and_the_host_is_put_in() {
    let ok = parse("noise\nLICO_JSON={\"supported\":true,\"endpoints\":[],\"host\":null}\n", "gpu-box").unwrap();
    assert_eq!(ok["host"], "gpu-box");
    assert_eq!(parse("LICO_ERR=other\n", "h").unwrap_err(), "remote_failed");
    assert_eq!(parse("", "h").unwrap_err(), "remote_failed");
    assert_eq!(parse("LICO_JSON={\"supported\":true}\n", "h").unwrap_err(), "remote_failed", "no endpoints: not an answer");
    assert_eq!(parse("LICO_JSON=not json\n", "h").unwrap_err(), "remote_failed");
}
