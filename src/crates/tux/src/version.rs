use serde::Serialize;

/// Version of the machine-readable (`--output json`) contract. Increment on
/// any incompatible change to JSON output.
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
