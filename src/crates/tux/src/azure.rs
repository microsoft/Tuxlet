//! The single boundary through which core logic invokes the Azure CLI.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::ffi::{OsStr, OsString};
use std::process::Command;

/// Overrides the Azure CLI executable. Tests point it at the fake `az`.
pub const AZ_PATH_ENV: &str = "TUX_AZ_PATH";

#[derive(Debug, thiserror::Error)]
pub enum AzError {
    #[error("could not start Azure CLI `{program}`: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Azure CLI failed (exit code {code:?}): {stderr}")]
    Failed { code: Option<i32>, stderr: String },
    #[error("Azure CLI returned unexpected output: {0}")]
    Parse(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub tenant_id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct AzCli {
    program: OsString,
    envs: Vec<(OsString, OsString)>,
}

impl AzCli {
    /// Uses `TUX_AZ_PATH` if set, otherwise `az` from `PATH`.
    pub fn from_env() -> Self {
        Self::with_program(program_from(std::env::var_os(AZ_PATH_ENV)))
    }

    pub fn with_program(program: impl Into<OsString>) -> Self {
        Self {
            program: program.into(),
            envs: Vec::new(),
        }
    }

    /// Adds an environment variable to every Azure CLI invocation.
    pub fn with_env(mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.envs
            .push((key.as_ref().to_owned(), value.as_ref().to_owned()));
        self
    }

    /// Runs `az` with `args` and parses its stdout as JSON.
    pub fn run_json<T: DeserializeOwned>(&self, args: &[&str]) -> Result<T, AzError> {
        let output = Command::new(&self.program)
            .args(args)
            .envs(self.envs.iter().map(|(k, v)| (k, v)))
            .output()
            .map_err(|source| AzError::Spawn {
                program: self.program.to_string_lossy().into_owned(),
                source,
            })?;
        if !output.status.success() {
            return Err(AzError::Failed {
                code: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }
        let value: Value = serde_json::from_slice(&output.stdout)?;
        Ok(serde_json::from_value(value)?)
    }

    /// The signed-in account and default subscription.
    pub fn account(&self) -> Result<Account, AzError> {
        self.run_json(&["account", "show", "--output", "json"])
    }
}

fn program_from(overridden: Option<OsString>) -> OsString {
    match overridden {
        Some(path) if !path.is_empty() => path,
        // `az` is a batch script on Windows.
        _ if cfg!(windows) => "az.cmd".into(),
        _ => "az".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_selects_program() {
        assert_eq!(
            program_from(Some("/x/fake".into())),
            OsString::from("/x/fake")
        );
    }

    #[test]
    fn empty_or_missing_override_uses_az() {
        let default = if cfg!(windows) { "az.cmd" } else { "az" };
        assert_eq!(program_from(None), OsString::from(default));
        assert_eq!(program_from(Some("".into())), OsString::from(default));
    }
}
