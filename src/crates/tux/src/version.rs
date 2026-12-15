use serde::Serialize;

/// Increment on incompatible changes to JSON results, errors, or exit codes.
pub const OUTPUT_PROTOCOL: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub version: &'static str,
    pub output_protocol: u32,
}

pub fn current() -> VersionInfo {
    VersionInfo {
        version: env!("CARGO_PKG_VERSION"),
        output_protocol: OUTPUT_PROTOCOL,
    }
}
