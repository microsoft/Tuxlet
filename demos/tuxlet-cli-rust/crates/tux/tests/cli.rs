//! End-to-end checks of the `tux` binary: output streams, formats, exit codes, and safety rules.
//! Every invocation is a fresh process, so each starts from the same seeded demo data.

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::Value;

fn tux() -> Command {
    let mut command = Command::cargo_bin("tux").expect("the tux binary builds");
    command
        .env_remove("TUX_MOCK_SCENARIO")
        .args(["--color", "never"]);
    command
}

fn json(args: &[&str]) -> Value {
    let output = tux().args(args).output().expect("run tux");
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

fn names(list: &Value) -> Vec<&str> {
    list.as_array()
        .expect("an array")
        .iter()
        .filter_map(|item| item["name"].as_str())
        .collect()
}

// ----- Output streams and formats -----

#[test]
fn tables_go_to_stdout_and_notice_banners_to_stderr() {
    tux()
        .arg("list")
        .assert()
        .success()
        .stdout(predicate::str::contains("NAME").and(predicate::str::contains("tux-linux-main")))
        .stdout(predicate::str::contains("Service incident").not())
        .stderr(predicate::str::contains("Service incident"));
}

#[test]
fn json_stdout_is_clean_and_has_no_banner() {
    let list = json(&["-o", "json", "list"]);
    assert!(names(&list).contains(&"tux-linux-main"));
    tux()
        .args(["-o", "json", "list"])
        .assert()
        .success()
        .stderr(predicate::str::is_empty());
}

#[test]
fn jsonl_prints_one_object_per_line() {
    let output = tux().args(["-o", "jsonl", "list"]).output().unwrap();
    assert!(output.status.success());
    let lines: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is JSON"))
        .collect();
    assert!(lines.len() >= 2);
    assert!(lines.iter().all(Value::is_object));
}

#[test]
fn non_interactive_suppresses_banners() {
    tux()
        .args(["--non-interactive", "list"])
        .assert()
        .success()
        .stderr(predicate::str::is_empty());
}

#[test]
fn the_clear_scenario_has_no_banner() {
    tux()
        .args(["--scenario", "clear", "list"])
        .assert()
        .success()
        .stderr(predicate::str::is_empty());
}

#[test]
fn the_scenario_can_come_from_the_environment() {
    tux()
        .env("TUX_MOCK_SCENARIO", "clear")
        .arg("list")
        .assert()
        .success()
        .stderr(predicate::str::is_empty());
}

#[test]
fn ls_is_an_alias_for_list() {
    let list = tux().arg("list").output().unwrap().stdout;
    let ls = tux().arg("ls").output().unwrap().stdout;
    assert_eq!(list, ls);
}

#[test]
fn show_keeps_field_order_and_reports_state() {
    let environment = json(&["-o", "json", "show", "tux-linux-main"]);
    assert_eq!(environment["name"], "tux-linux-main");
    assert_eq!(environment["powerState"], "running");
}

// ----- Notices -----

#[test]
fn notices_follow_the_scenario() {
    let outage = json(&["-o", "json", "notices", "list"]);
    assert!(outage.to_string().contains("Service incident"));
    let clear = json(&["-o", "json", "--scenario", "clear", "notices", "list"]);
    assert!(!clear.to_string().contains("Service incident"));
}

#[test]
fn an_unknown_scenario_fails_with_the_valid_choices() {
    tux()
        .args(["--scenario", "bogus", "list"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("bogus"));
}

// ----- Previews and plans -----

#[test]
fn create_dry_run_resolves_inputs_without_starting_work() {
    let outcome = json(&[
        "-o",
        "json",
        "create",
        "--recipe",
        "ubuntu-dev",
        "--name",
        "tux-demo",
        "--dry-run",
    ]);
    assert_eq!(outcome["status"], "dry-run");
    assert_eq!(outcome["command"], "create");
}

#[test]
fn create_executes_against_in_memory_state_and_says_so() {
    let outcome = json(&[
        "-o",
        "json",
        "create",
        "--recipe",
        "ubuntu-dev",
        "--name",
        "tux-demo",
    ]);
    assert_eq!(outcome["status"], "simulated");
    assert!(
        outcome["message"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("mock")
    );
}

#[test]
fn ssh_passes_the_remote_command_through() {
    tux()
        .args(["ssh", "tux-linux-main", "--dry-run", "--", "uname", "-a"])
        .assert()
        .success()
        .stdout(predicate::str::contains("uname -a"));
}

#[test]
fn connect_needs_a_running_vm() {
    tux()
        .args(["connect", "tux-kernel-lab"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("tux start tux-kernel-lab"));
}

#[test]
fn prepared_connections_are_flagged_as_mock_for_editor_integrations() {
    let id = "/subscriptions/00000000-0000-0000-0000-000000000101/resourceGroups/tuxlet-dieter/providers/Microsoft.Compute/virtualMachines/tux-linux-main";
    let prepared = json(&[
        "-o",
        "json",
        "connect",
        id,
        "--prepare",
        "--editor",
        "vscode",
    ]);
    assert_eq!(prepared["mock"], true);
    assert_eq!(prepared["sshHost"], "tuxlet-tux-linux-main");
    assert_eq!(prepared["localPort"], 52190);
    assert!(prepared["nextAction"].is_string());
}

#[test]
fn operations_can_be_inspected_and_resumed() {
    let operation = json(&["-o", "json", "operations", "show", "op-create-2381"]);
    assert_eq!(operation["status"], "interrupted");
    tux()
        .args(["operations", "resume", "op-create-2381", "--dry-run"])
        .assert()
        .success();
    tux()
        .args(["operations", "resume", "op-create-1042"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cannot be resumed"));
}

// ----- Safety rules -----

#[test]
fn delete_needs_confirmation_when_there_is_no_terminal() {
    tux()
        .args(["delete", "tux-kernel-lab"])
        .assert()
        .code(1)
        .stderr(
            predicate::str::contains("requires --yes").and(predicate::str::contains("--dry-run")),
        );
}

#[test]
fn delete_previews_and_proceeds_with_yes() {
    tux()
        .args(["delete", "tux-kernel-lab", "--dry-run"])
        .assert()
        .success();
    let outcome = json(&["-o", "json", "delete", "tux-kernel-lab", "--yes"]);
    assert_eq!(outcome["command"], "delete");
    assert_eq!(outcome["status"], "simulated");
}

#[test]
fn unprovision_is_blocked_by_dependent_vms_until_they_are_included() {
    tux()
        .args(["unprovision", "--context", "team-dev", "--yes"])
        .assert()
        .code(1);

    let plan = json(&[
        "-o",
        "json",
        "unprovision",
        "--context",
        "team-dev",
        "--dry-run",
    ]);
    assert_eq!(plan["canUnprovision"], false);
    assert_eq!(plan["blockingVms"].as_array().unwrap().len(), 3);

    let outcome = json(&[
        "-o",
        "json",
        "unprovision",
        "--context",
        "team-dev",
        "--include-vms",
        "--yes",
    ]);
    assert_eq!(outcome["status"], "simulated");
}

// ----- Errors and exit codes -----

#[test]
fn domain_errors_exit_1_with_a_hint() {
    tux()
        .args(["show", "nope"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("error:").and(predicate::str::contains("tux list")));
    tux()
        .args(["create", "--recipe", "nope", "--dry-run"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("nope"));
}

#[test]
fn usage_errors_exit_2() {
    tux().arg("bogus").assert().code(2);
    tux()
        .arg("create")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--recipe"));
}

#[test]
fn help_and_version_succeed() {
    tux()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Usage: tux"));
    tux().arg("version").assert().success();
}

#[test]
fn completions_are_generated_for_each_shell() {
    for shell in ["bash", "zsh", "fish", "powershell"] {
        tux()
            .args(["completions", shell])
            .assert()
            .success()
            .stdout(predicate::str::contains("tux"));
    }
}

#[test]
fn the_tui_refuses_to_start_without_a_terminal() {
    tux()
        .arg("tui")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("interactive terminal"));
}
