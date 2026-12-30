use super::{extract_at_query, format_insert_token};

#[test]
fn extract_at_query_handles_leading_inline_and_quoted_prefixes() {
    assert_eq!(extract_at_query("@Pri", 4), Some((0, 4, "Pri".into())));
    assert_eq!(extract_at_query("hello @Pri-Avatar", 17), Some((6, 17, "Pri-Avatar".into())));
    assert_eq!(extract_at_query("@\"Pri Ava", 9), Some((0, 9, "Pri Ava".into())));
    assert_eq!(extract_at_query("email@domain.com", 16), None);
    assert_eq!(extract_at_query("@Pri-Avatar hello", 17), None);
}

#[test]
fn format_insert_token_quotes_whitespace_names() {
    assert_eq!(format_insert_token("Pri-Avatar", "sf87442cc739"), "@Pri-Avatar");
    assert_eq!(format_insert_token("Pri Avatar", "sf87442cc739"), "@\"Pri Avatar\"");
    assert_eq!(format_insert_token("", "sf87442cc739"), "@sf87442");
}
