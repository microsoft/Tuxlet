//! Helpers for tests that use the fake `az` process.
#![allow(dead_code)]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;
use tuxlet_core::azure::{AZ_PATH_ENV, AzCli};

pub struct FakeAz {
    dir: TempDir,
    expected: usize,
}

impl FakeAz {
    /// Scripts the exact, ordered `az` calls a test expects.
    pub fn new(calls: Value) -> Self {
        let expected = calls.as_array().expect("script must be an array").len();
        let dir = tempfile::tempdir().expect("temp dir");
        fs::write(dir.path().join("script.json"), calls.to_string()).expect("write script");
        fs::write(dir.path().join("state"), "0").expect("write state");
        Self { dir, expected }
    }

    /// The `tux-fake-az` binary from the `tux-test-fakes` package. Cargo only
    /// exposes binaries of the package under test, so it is found next to the
    /// `deps` directory holding this test executable.
    pub fn program() -> PathBuf {
        let exe = std::env::current_exe().expect("test executable path");
        let dir = exe
            .parent()
            .and_then(Path::parent)
            .expect("target profile directory");
        let path = dir.join(format!("tux-fake-az{}", std::env::consts::EXE_SUFFIX));
        assert!(
            path.is_file(),
            "{} not found; run `cargo test --workspace` to build tux-test-fakes",
            path.display()
        );
        path
    }

    pub fn envs(&self) -> [(&'static str, PathBuf); 2] {
        [
            ("TUX_FAKE_AZ_SCRIPT", self.dir.path().join("script.json")),
            ("TUX_FAKE_AZ_STATE", self.dir.path().join("state")),
        ]
    }

    /// A core runner wired to this fake.
    pub fn az_cli(&self) -> AzCli {
        self.envs()
            .into_iter()
            .fold(AzCli::with_program(Self::program()), |cli, (k, v)| {
                cli.with_env(k, v)
            })
    }

    /// Points a `tux` process at this fake.
    pub fn configure(&self, command: &mut Command) {
        command.env(AZ_PATH_ENV, Self::program()).envs(self.envs());
    }

    pub fn remaining(&self) -> usize {
        let done: usize = fs::read_to_string(self.dir.path().join("state"))
            .expect("read state")
            .trim()
            .parse()
            .expect("state is a number");
        self.expected - done
    }

    /// Fails the test if any scripted call was not made.
    pub fn assert_consumed(&self) {
        let remaining = self.remaining();
        assert_eq!(
            remaining, 0,
            "{remaining} scripted az call(s) were not made"
        );
    }
}
