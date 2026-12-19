//! The single boundary through which core logic invokes the Azure CLI.

use crate::context::Context;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::ffi::{OsStr, OsString};
use std::process::{Command, Stdio};
use uuid::Uuid;

/// Overrides the Azure CLI executable. Tests point it at the fake `az`.
pub const AZ_PATH_ENV: &str = "TUX_AZ_PATH";

#[derive(Debug, thiserror::Error)]
pub enum AzError {
    #[error(
        "Could not start Azure CLI `{program}`: {source}. Install Azure CLI or check PATH and TUX_AZ_PATH."
    )]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Azure CLI failed (exit code {code:?}): {stderr}")]
    Failed { code: Option<i32>, stderr: String },
    #[error("Azure CLI returned unexpected output: {0}")]
    Parse(#[from] serde_json::Error),
    #[error(
        "Could not verify Azure sign-in for subscription {subscription}. Check access and run `az login --tenant {tenant}`."
    )]
    SignIn { subscription: Uuid, tenant: Uuid },
    #[error(
        "Azure CLI returned a different {0}. Check the selected context with `tux context list`."
    )]
    Mismatch(&'static str),
    #[error(
        "Azure CLI did not report an enabled subscription with a signed-in user. Check `az account list` and run `az login`."
    )]
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub tenant_id: String,
    pub name: String,
}

#[derive(Deserialize)]
struct ScopedAccount {
    #[serde(flatten)]
    account: Account,
    state: String,
    user: User,
}

#[derive(Deserialize)]
struct User {
    name: String,
}

pub struct Identity {
    pub user: String,
    pub subscription_name: String,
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

    fn run(&self, args: &[&str], stdout: Stdio) -> Result<Vec<u8>, AzError> {
        let output = Command::new(&self.program)
            .args(args)
            .envs(self.envs.iter().map(|(k, v)| (k, v)))
            .stdout(stdout)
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
        Ok(output.stdout)
    }

    /// Runs `az` with `args` and parses its stdout as JSON.
    pub fn run_json<T: DeserializeOwned>(&self, args: &[&str]) -> Result<T, AzError> {
        let value: Value = serde_json::from_slice(&self.run(args, Stdio::piped())?)?;
        Ok(serde_json::from_value(value)?)
    }

    /// The signed-in account and default subscription.
    pub fn account(&self) -> Result<Account, AzError> {
        self.run_json(&["account", "show", "--output", "json"])
    }

    /// Check the requested scope without relying on or changing the az default.
    pub fn check_sign_in(&self, context: &Context) -> Result<Identity, AzError> {
        let subscription = context.subscription_id.to_string();
        let sign_in_error = |err| match err {
            AzError::Failed { .. } => AzError::SignIn {
                subscription: context.subscription_id,
                tenant: context.tenant_id,
            },
            other => other,
        };
        let scoped: ScopedAccount = self
            .run_json(&[
                "account",
                "show",
                "--subscription",
                &subscription,
                "--output",
                "json",
            ])
            .map_err(sign_in_error)?;
        if !scoped.account.id.eq_ignore_ascii_case(&subscription) {
            return Err(AzError::Mismatch("subscription"));
        }
        if !scoped
            .account
            .tenant_id
            .eq_ignore_ascii_case(&context.tenant_id.to_string())
        {
            return Err(AzError::Mismatch("tenant"));
        }
        if !scoped.state.eq_ignore_ascii_case("Enabled") || scoped.user.name.trim().is_empty() {
            return Err(AzError::Unavailable);
        }

        // `account show` can succeed from a stale cache. Let az verify access
        // without returning a token to this process.
        self.run(
            &[
                "account",
                "get-access-token",
                "--subscription",
                &subscription,
                "--output",
                "none",
            ],
            Stdio::null(),
        )
        .map_err(sign_in_error)?;
        Ok(Identity {
            user: scoped.user.name,
            subscription_name: scoped.account.name,
        })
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
