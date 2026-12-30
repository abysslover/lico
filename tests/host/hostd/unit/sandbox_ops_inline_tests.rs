use super::*;

#[test]
fn sandbox_ops_names_are_distinct() {
    let unique: std::collections::HashSet<&str> = NAMES.iter().copied().collect();
    assert_eq!(unique.len(), NAMES.len());
}
