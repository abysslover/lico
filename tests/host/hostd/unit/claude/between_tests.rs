use super::*;

#[test]
fn the_results_of_a_batch_are_counted_as_long_as_they_were_and_a_picture_is_not() {
    let calls = |text: &str| json!([{"tool_name": "Read", "tool_response": [{"type": "text", "text": text}]}]);
    assert!((1_000..1_050).contains(&weight(&calls(&"x".repeat(3_500)))));
    assert!(weight(&calls(&format!("{}\u{1}35000", "x".repeat(3_500)))) > 10_000, "what the reader left out");
    assert!(weight(&calls(&"x".repeat(9_000_000))) < 30_000);
    assert!(weight(&json!([{"tool_response": {"base64": "x".repeat(500_000)}}])) < 10);
}
