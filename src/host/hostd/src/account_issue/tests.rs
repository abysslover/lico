//! The reading of a lost login (`M25-P23`): the messages are the ones measured on a signed-out program, the others are the cases the rule must leave alone.

use super::*;
use serde_json::json;

fn signed_out_assistant() -> Value {
    json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Not logged in. Please run /login"}]}, "error": "authentication_failed", "is_api_error_message": true})
}

fn signed_out_result() -> Value {
    json!({"type": "result", "subtype": "success", "is_error": true, "api_error_status": null, "terminal_reason": "api_error", "result": "Not logged in. Please run /login"})
}

#[test]
fn the_assistant_message_of_a_signed_out_program_names_the_issue() {
    assert_eq!(named(&signed_out_assistant()), Some("authentication_failed"));
}

#[test]
fn every_category_of_the_list_is_named_and_nothing_else_is() {
    // the names are spelled out here (the program's documentation lists them): a test that only walks the constant cannot see a name that is wrong in it
    assert_eq!(ACCOUNT_ISSUES, ["authentication_failed", "oauth_org_not_allowed", "account_on_hold", "billing_error", "rate_limit"]);
    for issue in ACCOUNT_ISSUES {
        assert_eq!(named(&json!({"error": issue})), Some(issue));
    }
    for other in [json!({"error": "invalid_request"}), json!({"error": "max_output_tokens"}), json!({"error": ""}), json!({"error": 401}), json!({"error": null}), json!({}), json!({"error": ["rate_limit"]})] {
        assert_eq!(named(&other), None, "{other}");
    }
}

#[test]
fn a_failed_result_takes_the_issue_the_assistant_named_when_its_status_is_empty() {
    assert_eq!(of_result(&signed_out_result(), Some("authentication_failed")), Some("authentication_failed"));
    assert_eq!(of_result(&signed_out_result(), None), None, "an error result with no status and no name has no issue");
}

#[test]
fn the_status_of_a_result_decides_before_the_name() {
    for (status, issue) in [(401, "authentication_failed"), (403, "authentication_failed"), (402, "billing_error"), (429, "rate_limit")] {
        let result = json!({"is_error": true, "api_error_status": status});
        assert_eq!(of_result(&result, None), Some(issue), "{status}");
        assert_eq!(of_result(&result, Some("account_on_hold")), Some(issue), "the status wins over the name: {status}");
    }
    assert_eq!(of_result(&json!({"is_error": true, "api_error_status": 500}), None), None);
    assert_eq!(of_result(&json!({"is_error": true, "api_error_status": 500}), Some("rate_limit")), Some("rate_limit"));
}

#[test]
fn a_result_that_is_not_an_error_has_no_issue_whatever_was_named() {
    assert_eq!(of_result(&json!({"is_error": false, "subtype": "success", "api_error_status": 401}), Some("rate_limit")), None);
    assert_eq!(of_result(&json!({"subtype": "success"}), Some("rate_limit")), None);
}

#[test]
fn a_failed_turn_is_never_called_a_success() {
    let signed_out = signed_out_result();
    assert_eq!(failed_word(&signed_out, Some("authentication_failed")), "authentication_failed");
    assert_eq!(failed_word(&signed_out, None), "error");
    assert_eq!(failed_word(&json!({"subtype": ""}), None), "error");
    assert_eq!(failed_word(&json!({}), Some("rate_limit")), "rate_limit");
}

#[test]
fn a_subtype_that_says_what_happened_is_kept() {
    assert_eq!(failed_word(&json!({"subtype": "error_during_execution", "is_error": true}), Some("authentication_failed")), "error_during_execution");
    assert_eq!(failed_word(&json!({"subtype": "error_max_turns"}), None), "error_max_turns");
}
