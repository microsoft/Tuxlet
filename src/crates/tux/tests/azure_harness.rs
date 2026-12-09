mod support;

use serde_json::json;
use support::FakeAz;
use tuxlet_core::azure::{Account, AzError};

const ACCOUNT_SHOW: [&str; 4] = ["account", "show", "--output", "json"];

#[test]
fn account_returns_scripted_response() {
    let fake = FakeAz::new(json!([{
        "args": ACCOUNT_SHOW,
        "response": {"id": "sub-1", "tenantId": "tenant-1", "name": "Dev", "user": {"name": "a"}}
    }]));

    let account = fake.az_cli().account().expect("account");

    assert_eq!(
        account,
        Account {
            id: "sub-1".into(),
            tenant_id: "tenant-1".into(),
            name: "Dev".into(),
        }
    );
    fake.assert_consumed();
}

#[test]
fn mismatched_call_fails_naming_expected_and_actual() {
    let fake = FakeAz::new(json!([{ "args": ["group", "list"], "response": [] }]));

    let error = fake.az_cli().account().unwrap_err();

    let AzError::Failed { stderr, .. } = error else {
        panic!("expected Failed, got {error:?}");
    };
    assert!(stderr.contains(r#"expected ["group", "list"]"#), "{stderr}");
    assert!(stderr.contains(r#"got ["account", "show""#), "{stderr}");
    assert_eq!(fake.remaining(), 1);
}

#[test]
fn call_beyond_script_fails() {
    let fake = FakeAz::new(json!([]));

    let error = fake.az_cli().account().unwrap_err();

    assert!(
        matches!(&error, AzError::Failed { stderr, .. } if stderr.contains("unexpected az call")),
        "{error:?}"
    );
}

#[test]
fn scripted_error_propagates_exit_code_and_message() {
    let fake = FakeAz::new(json!([{
        "args": ACCOUNT_SHOW,
        "error": "Please run 'az login' to setup account.",
        "exitCode": 3
    }]));

    let error = fake.az_cli().account().unwrap_err();

    assert!(
        matches!(&error, AzError::Failed { code: Some(3), stderr } if stderr.contains("az login")),
        "{error:?}"
    );
    fake.assert_consumed();
}

#[test]
fn malformed_response_is_a_parse_error() {
    let fake = FakeAz::new(json!([{ "args": ACCOUNT_SHOW, "response": {"id": 1} }]));

    assert!(matches!(fake.az_cli().account(), Err(AzError::Parse(_))));
}

#[test]
#[should_panic(expected = "1 scripted az call(s) were not made")]
fn unused_scripted_calls_fail_the_test() {
    let fake = FakeAz::new(json!([
        { "args": ACCOUNT_SHOW, "response": {"id": "s", "tenantId": "t", "name": "n"} },
        { "args": ["group", "list"], "response": [] }
    ]));

    fake.az_cli().account().expect("first call succeeds");
    fake.assert_consumed();
}
