//! The shared table of lines of provider text and the records they become (`tests/fixtures/provider_text.json`), checked against `lico_text::leads::agent_record`.
//! The test lived in `leads.rs` until the module became the component `lico-text` (M28-P05b), whose tests read nothing outside it. The reference mapping
//! (`tests/stage/src/reference/codex.rs`) and the built program (`tests/stage/tests/all/tools/leads.rs`) are tested against the same table.

use lico_text::leads::agent_record;

#[test]
fn the_shared_table_of_provider_text_gives_the_records_it_lists() {
    let table: serde_json::Value = serde_json::from_str(include_str!("../../../../tests/fixtures/provider_text.json")).unwrap();
    let text = |v: &serde_json::Value| match v.as_str() {
        Some(s) => s.to_string(),
        None => v["prefix"].as_str().unwrap().to_string() + &v["unit"].as_str().unwrap().repeat(v["times"].as_u64().unwrap() as usize),
    };
    let rows: Vec<_> = table["rows"].as_array().unwrap().iter().chain(table["long"].as_array().unwrap()).collect();
    assert!(rows.len() > 90);
    let wrong: Vec<&str> = rows.into_iter().filter(|row| agent_record(&text(&row["line"]), lico_core::wire::MAX_INPUT_TEXT) != text(&row["record"])).map(|row| row["why"].as_str().unwrap()).collect();
    assert_eq!(wrong, Vec::<&str>::new());
}
