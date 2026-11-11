//! Tuxlet Azure runtime used by the `tux` CLI: deployment configuration, policy,
//! Azure CLI orchestration, connection sessions, and local state.

pub mod azure;
pub mod bootstrap;
pub mod config;
pub mod enterprise;
pub mod policy;
pub mod sessions;
pub mod store;
pub mod templates;

use anyhow::{Context, Result, bail};
use serde_json::Value;

pub fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .with_context(|| format!("Azure response is missing string field {key}"))
}

pub fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn name(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 63
        || !value.as_bytes()[0].is_ascii_alphanumeric()
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        bail!(
            "Use a name of 1-63 letters, digits, hyphens or underscores, starting with a letter or digit."
        );
    }
    Ok(())
}
