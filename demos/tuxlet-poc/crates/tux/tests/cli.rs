//! Process-level checks of the `tux` binary that need no Azure access: parsing, output streams,
//! formats, and exit codes. Azure behavior is covered by `azure_cli.rs` with a fake `az`.

use std::path::PathBuf;

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

/// Runs `tux` against the example deployment with private state and an `az` that does not exist,
/// so any accidental Azure call fails instead of reaching a real subscription.
fn tux(temp: &TempDir) -> Command {
    let mut command = Command::cargo_bin("tux").expect("the tux binary builds");
    command
        .env(
            "TUX_POC_CONFIG",
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.example.json"),
        )
        .env("TUX_POC_DATA_DIR", temp.path().join("data"))
        .env("TUX_POC_AZ", temp.path().join("missing-az"))
        .env_remove("TUX_POC_CATALOG")
        .args(["--color", "never"]);
    command
}

fn json(temp: &TempDir, args: &[&str]) -> Value {
    let output = tux(temp).args(args).output().expect("run tux");
    assert!(
        output.status.success(),
        "tux {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "stdout of tux {args:?} is not JSON ({error}): {}",
            String::from_utf8_lossy(&output.stdout)
        )
    })
}

// ----- Output streams and formats -----

#[test]
fn version_reports_the_azure_protocol_on_clean_stdout() {
    let temp = TempDir::new().unwrap();
    let version = json(&temp, &["-o", "json", "version"]);
    assert_eq!(version["mode"], "azure");
    assert_eq!(version["protocol"], "2");
    assert!(version.get("mock").is_none());
    tux(&temp)
        .args(["-o", "json", "version"])
        .assert()
        .success()
        .stderr(predicate::str::is_empty());
}

#[test]
fn json_and_jsonl_keep_stdout_machine_readable() {
    let temp = TempDir::new().unwrap();
    let recipes = json(&temp, &["-o", "json", "catalog", "list"]);
    assert!(recipes.to_string().contains("ubuntu-24_04-lts"));

    let output = tux(&temp)
        .args(["-o", "jsonl", "catalog", "list"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let lines: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is JSON"))
        .collect();
    assert!(!lines.is_empty());
    assert!(lines.iter().all(Value::is_object));
}

#[test]
fn tables_go_to_stdout() {
    let temp = TempDir::new().unwrap();
    tux(&temp)
        .args(["--non-interactive", "catalog", "list"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty().not())
        .stderr(predicate::str::is_empty());
}

#[test]
fn ls_is_an_alias_for_list() {
    let temp = TempDir::new().unwrap();
    let list = tux(&temp).args(["list", "--help"]).output().unwrap().stdout;
    let ls = tux(&temp).args(["ls", "--help"]).output().unwrap().stdout;
    assert_eq!(list, ls);
}

// ----- Errors and exit codes -----

#[test]
fn azure_failures_exit_1_with_nothing_on_stdout() {
    let temp = TempDir::new().unwrap();
    tux(&temp)
        .args(["-o", "json", "list"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("error:"));
}

#[test]
fn usage_errors_exit_2() {
    let temp = TempDir::new().unwrap();
    tux(&temp).arg("bogus").assert().code(2);
    tux(&temp)
        .arg("create")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--recipe"));
}

#[test]
fn rdp_yubikey_options_require_forwarding_and_preserve_setup_only() {
    let temp = TempDir::new().unwrap();
    tux(&temp)
        .args(["rdp", "vm", "--bus-id", "1-2"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--yubikey"));
    tux(&temp)
        .args(["rdp", "vm", "--setup", "-y"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn the_removed_offline_mock_options_are_rejected() {
    let temp = TempDir::new().unwrap();
    for args in [["--backend", "mock"], ["--scenario", "outage"]] {
        tux(&temp).args(args).arg("version").assert().code(2);
    }
}

#[test]
fn help_and_version_succeed() {
    let temp = TempDir::new().unwrap();
    tux(&temp)
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Usage: tux"))
        .stdout(predicate::str::contains("mock").not());
    tux(&temp).arg("version").assert().success();
}

#[test]
fn completions_are_generated_for_each_shell() {
    let temp = TempDir::new().unwrap();
    for shell in ["bash", "zsh", "fish", "powershell"] {
        tux(&temp)
            .args(["completions", shell])
            .assert()
            .success()
            .stdout(predicate::str::contains("tux"));
    }
}
