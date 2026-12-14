mod support;

use serde_json::{Value, json};
use std::process::Command;
use support::FakeAz;

fn tux(fake: &FakeAz) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tux"));
    fake.configure(&mut command);
    command
}

#[test]
fn version_json_is_the_versioned_contract() {
    // An empty script makes any az call fail instead of reaching Azure.
    let fake = FakeAz::new(json!([]));
    let output = tux(&fake)
        .args(["version", "--output", "json"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let value: Value = serde_json::from_slice(&output.stdout).expect("one JSON object");
    assert_eq!(
        value,
        json!({ "version": env!("CARGO_PKG_VERSION"), "outputProtocol": 1 })
    );
}

#[test]
fn version_text_names_cli_and_protocol() {
    let fake = FakeAz::new(json!([]));
    let output = tux(&fake).arg("version").output().unwrap();

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        format!("tux {} (output protocol 1)", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn unknown_command_fails() {
    let fake = FakeAz::new(json!([]));
    let output = tux(&fake).arg("no-such-command").output().unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no-such-command"));
}
