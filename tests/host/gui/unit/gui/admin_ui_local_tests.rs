use super::super::super::scroll_oracle::app;
use crate::gui::ui::Row;

#[test]
fn a_local_session_has_no_account_to_change_and_no_permission_mode_to_switch_and_says_so() {
    let mut a = app(1.0, false);
    a.session = "s".into();
    a.ui.rows = vec![Row { session: "s".into(), provider: "local".into(), state: "disconnected".into(), ..Default::default() }];
    assert_eq!(a.rebind_reason(), Some("a local session has no account"));
    assert_eq!(a.mode_reason(), Some("a local session has no permission mode"));
    a.ui.rows[0].provider = "agy".into();
    assert_eq!(a.rebind_reason(), Some("an agy session keeps the account it started with"), "its account is the home it runs in: no switch");
    assert_eq!(a.mode_reason(), None, "but its permission mode is the person's to switch");
    a.ui.rows[0].provider = "claude".into();
    assert_eq!(a.rebind_reason(), None);
}
