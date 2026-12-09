use serde_json::json;
use std::fs;
use std::process::{Command, Output};
use tempfile::TempDir;

fn run(script: serde_json::Value, args: &[&str]) -> (Output, TempDir) {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("script.json"), script.to_string()).expect("write script");
    fs::write(dir.path().join("state"), "0").expect("write state");
    let output = Command::new(env!("CARGO_BIN_EXE_tux-fake-az"))
        .args(args)
        .env("TUX_FAKE_AZ_SCRIPT", dir.path().join("script.json"))
        .env("TUX_FAKE_AZ_STATE", dir.path().join("state"))
        .output()
        .expect("run fake az");
    (output, dir)
}

fn state(dir: &TempDir) -> String {
    fs::read_to_string(dir.path().join("state")).expect("read state")
}

#[test]
fn matching_call_prints_response_and_advances() {
    let (output, dir) = run(
        json!([{ "args": ["group", "list"], "response": [{"name": "rg"}] }]),
        &["group", "list"],
    );

    assert!(output.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap(),
        json!([{"name": "rg"}])
    );
    assert_eq!(state(&dir), "1");
}

#[test]
fn mismatched_call_fails_naming_expected_and_actual() {
    let (output, dir) = run(
        json!([{ "args": ["group", "list"], "response": [] }]),
        &["account", "show"],
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(97));
    assert!(stderr.contains(r#"expected ["group", "list"]"#), "{stderr}");
    assert!(stderr.contains(r#"got ["account", "show"]"#), "{stderr}");
    assert_eq!(state(&dir), "0");
}

#[test]
fn call_beyond_script_fails() {
    let (output, _dir) = run(json!([]), &["account", "show"]);

    assert_eq!(output.status.code(), Some(97));
    assert!(String::from_utf8_lossy(&output.stderr).contains("unexpected az call"));
}
