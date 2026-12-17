//! CTAP commands, status codes, and the local GetInfo response.

use std::io;

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use crate::hid::MAX_MESSAGE;

pub const OPERATION_TIMEOUT_MS: u32 = 90_000;

// CTAP command bytes the relay handles.
pub const CTAP_MAKE_CREDENTIAL: u8 = 0x01;
pub const CTAP_GET_ASSERTION: u8 = 0x02;
pub const CTAP_GET_INFO: u8 = 0x04;

const CTAP_OK: u8 = 0x00;
pub const CTAP_INVALID_COMMAND: u8 = 0x01;
pub const CTAP_INVALID_PARAMETER: u8 = 0x02;
pub const CTAP_INVALID_LENGTH: u8 = 0x03;
pub const CTAP_KEEPALIVE_CANCEL: u8 = 0x2d;
pub const CTAP_OPERATION_DENIED: u8 = 0x27;
pub const CTAP_OTHER: u8 = 0x7f;

// Answered locally for every authenticatorGetInfo. Without maxCredentialCountInList
// and maxCredentialIdLength, Chromium batches allow lists one credential at a time and
// probes each with silent (up=false) requests, which Windows cannot serve.
const GET_INFO: GetInfo = GetInfo {
    versions: &["FIDO_2_0"],
    aaguid: [0; 16],
    options: Options {
        rk: true,
        up: true,
        uv: true,
    },
    max_msg_size: MAX_MESSAGE,
    max_credential_count_in_list: 16,
    max_credential_id_length: 256,
};

struct GetInfo {
    versions: &'static [&'static str],
    aaguid: [u8; 16],
    options: Options,
    max_msg_size: usize,
    max_credential_count_in_list: usize,
    max_credential_id_length: usize,
}

#[derive(Serialize)]
struct Options {
    rk: bool,
    up: bool,
    uv: bool,
}

impl Serialize for GetInfo {
    // CTAP keys GetInfo fields by integer, in ascending order.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(6))?;
        map.serialize_entry(&0x01, self.versions)?;
        map.serialize_entry(&0x03, serde_bytes::Bytes::new(&self.aaguid))?;
        map.serialize_entry(&0x04, &self.options)?;
        map.serialize_entry(&0x05, &self.max_msg_size)?;
        map.serialize_entry(&0x07, &self.max_credential_count_in_list)?;
        map.serialize_entry(&0x08, &self.max_credential_id_length)?;
        map.end()
    }
}

// A CTAP status byte of 0 followed by the GetInfo map.
pub fn get_info_response() -> Vec<u8> {
    let mut response = vec![CTAP_OK];
    ciborium::into_writer(&GET_INFO, &mut response).expect("GetInfo serializes");
    response
}

pub fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
