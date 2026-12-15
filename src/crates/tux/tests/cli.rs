mod support;

use serde_json::{Value, json};
use std::process::{Command, Output};
use support::FakeAz;

fn tux(args: &[&str], exit_code: i32) -> Output {
    // An empty script makes any az call fail instead of reaching Azure.
    let fake = FakeAz::new(json!([]));
    let mut command = Command::new(env!("CARGO_BIN_EXE_tux"));
    fake.configure(&mut command);
    let output = command.args(args).output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(exit_code),
        "{args:?}: {output:?}"
    );
    if exit_code == 0 {
        assert!(output.stderr.is_empty(), "{args:?}: {output:?}");
    } else {
        assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
    }
    output
}

#[test]
fn version_json_is_the_versioned_contract() {
    for args in [
        &["version", "--output", "json"][..],
        &["--output=json", "version"],
        &["--version", "--output", "json"],
        &["--output=json", "-V"],
    ] {
        let output = tux(args, 0);
        let value: Value = serde_json::from_slice(&output.stdout).expect("one JSON object");
        assert_eq!(
            value,
            json!({ "version": env!("CARGO_PKG_VERSION"), "outputProtocol": 1 })
        );
    }
}

#[test]
fn version_text_names_cli_and_protocol() {
    let output = tux(&["version"], 0);
    assert_eq!(
        std::str::from_utf8(&output.stdout).unwrap(),
        format!("tux {} (output protocol 1)\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        tux(&["--output", "text", "version"], 0).stdout,
        output.stdout
    );
}

#[test]
fn help_describes_root_and_command_in_text_and_json() {
    for args in [
        &["help"][..],
        &["--help"],
        &["-h"],
        &["help", "version"],
        &["version", "--help"],
    ] {
        let help = String::from_utf8(tux(args, 0).stdout).unwrap();
        assert!(help.contains("Usage: tux"));
        assert!(help.contains("--output"));
        if args.contains(&"version") {
            assert!(help.contains("version [OPTIONS]"));
        } else {
            assert!(help.contains("Commands:"));
            assert!(help.contains("version"));
        }

        let mut json_args = args.to_vec();
        json_args.push("--output=json");
        let output = tux(&json_args, 0);
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value, json!({ "help": help.trim_end() }));
    }
}

#[test]
fn usage_errors_are_diagnostics_not_results() {
    for (args, detail) in [
        (&[][..], "Usage:"),
        (&["no-such-command"], "no-such-command"),
        (&["version", "--unknown"], "--unknown"),
        (&["version", "--output"], "--output"),
        (&["version", "--output", "xml"], "xml"),
        (&["--help", "--output"], "--output"),
        (&["version", "--", "--output=json"], "--output=json"),
    ] {
        let output = tux(args, 2);
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(detail), "{args:?}: {error}");
        assert!(!error.starts_with('{'), "{args:?}: {error}");
    }
}

#[test]
fn json_usage_errors_have_a_stable_code_even_when_parsing_stops_early() {
    for (args, detail) in [
        (&["--output", "json"][..], "subcommand"),
        (&["no-such-command", "--output", "json"], "no-such-command"),
        (&["--output=json", "help", "unknown"], "unknown"),
        (&["version", "--unknown", "--output=json"], "--unknown"),
        (&["version", "--output=json", "--output=text"], "--output"),
    ] {
        let output = tux(args, 2);
        let value: Value = serde_json::from_slice(&output.stderr).expect("one JSON error");
        let message = value["error"]["message"].as_str().unwrap();
        assert!(message.contains(detail), "{args:?}: {message}");
        assert_eq!(
            value,
            json!({"error": {"code": "usage_error", "message": message}})
        );
    }
}

#[test]
fn closed_stdout_pipe_reports_a_runtime_error() {
    let fake = FakeAz::new(json!([]));
    let mut command = Command::new(env!("CARGO_BIN_EXE_tux"));
    fake.configure(&mut command);
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = command
        .args(["version", "--output", "json"])
        .stdout(writer)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let value: Value = serde_json::from_slice(&output.stderr).expect("one JSON error");
    let message = value["error"]["message"].as_str().unwrap();
    assert!(message.contains("stdout"), "{message}");
    assert_eq!(
        value,
        json!({"error": {"code": "runtime_error", "message": message}})
    );
}
