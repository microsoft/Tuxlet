//! The relay's direct path to Windows WebAuthn when you RDP into Linux with xrdp. It
//! opens the session's WebAuthN_Channel through xrdp-chansrv's API socket, which mstsc
//! serves with your PC's authenticators. This module validates CTAP requests and
//! wraps and unwraps them as MS-RDPEWA messages.

use std::io::{self, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use ciborium::Value;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zerocopy::byteorder::little_endian::U32;
use zerocopy::{Immutable, IntoBytes, Unaligned};

use crate::ctap::{invalid, CTAP_GET_ASSERTION, CTAP_MAKE_CREDENTIAL};
use crate::hid::MAX_MESSAGE;

const SOCKET_DIR: &str = "/run/xrdp/sockdir";
const CHANNEL_NAME: [u8; 16] = *b"WebAuthN_Channel";
const WTS_CHANNEL_OPTION_DYNAMIC: u32 = 1;
// chansrv acknowledges the open only after the RDP client accepts the channel.
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_RESPONSE: usize = 64 * 1024;

const COMMAND_WEBAUTHN: u32 = 5;
const COMMAND_CANCEL: u32 = 7;
const COMMAND_API_VERSION: u32 = 8;
const WEBAUTHN_FLAGS: u32 = 0x0040_0000;
// HRESULT_FROM_WIN32(ERROR_CANCELLED)
pub const ERROR_CANCELLED: u32 = 0x8007_04C7;
pub const NTE_USER_CANCELLED: u32 = 0x8009_0036;

// The header xrdpapi's WTSVirtualChannelOpenEx sends to chansrv; all fields are
// little-endian.
#[derive(IntoBytes, Immutable, Unaligned)]
#[repr(C)]
struct OpenRequest {
    length: U32,
    version: U32,
    name_length: U32,
    name: [u8; CHANNEL_NAME.len()],
    flags: U32,
}

fn socket_path(display: u32) -> PathBuf {
    PathBuf::from(format!("{SOCKET_DIR}/xrdpapi_{display}"))
}

// Parses the display number from DISPLAY the way xrdpapi does: the digits after the
// last colon, ignoring any screen number.
pub fn display_number(display: &str) -> Option<u32> {
    let (_, number) = display.rsplit_once(':')?;
    number.split('.').next()?.parse().ok()
}

// Opens WebAuthN_Channel as a dynamic virtual channel. The returned stream is
// nonblocking and carries raw channel bytes in both directions.
pub fn open(display: u32) -> io::Result<UnixStream> {
    let path = socket_path(display);
    let mut stream = UnixStream::connect(&path).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("connecting to {}: {error}", path.display()),
        )
    })?;
    check_peer_uid(&stream, rustix::process::geteuid().as_raw())?;
    stream.set_read_timeout(Some(OPEN_TIMEOUT))?;
    stream.set_write_timeout(Some(OPEN_TIMEOUT))?;
    let request = OpenRequest {
        length: U32::new(size_of::<OpenRequest>() as u32),
        version: U32::new(0),
        name_length: U32::new(CHANNEL_NAME.len() as u32),
        name: CHANNEL_NAME,
        flags: U32::new(WTS_CHANNEL_OPTION_DYNAMIC),
    };
    stream.write_all(request.as_bytes())?;
    let mut status = [0; 4];
    stream
        .read_exact(&mut status)
        .map_err(|error| match error.kind() {
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => io::Error::new(
                io::ErrorKind::TimedOut,
                "the RDP client did not open WebAuthN_Channel",
            ),
            _ => error,
        })?;
    match u32::from_le_bytes(status) {
        0 => (),
        code => {
            return Err(io::Error::other(format!(
                "the RDP client refused WebAuthN_Channel (status {code})"
            )))
        }
    }
    stream.set_read_timeout(None)?;
    stream.set_write_timeout(None)?;
    stream.set_nonblocking(true)?;
    Ok(stream)
}

fn check_peer_uid(stream: &UnixStream, expected: libc::uid_t) -> io::Result<()> {
    let mut credentials = MaybeUninit::<libc::ucred>::uninit();
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    // Read the kernel's ucred directly: a peer outside our PID namespace can have PID 0.
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            credentials.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    if size as usize != size_of::<libc::ucred>() {
        return Err(io::Error::other("unexpected chansrv SO_PEERCRED length"));
    }
    let uid = unsafe { credentials.assume_init() }.uid;
    if uid != expected {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("chansrv peer UID {uid} does not match session UID {expected}"),
        ));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Request<'a> {
    command: u32,
    flags: u32,
    timeout: u32,
    #[serde(with = "serde_bytes")]
    transaction_id: [u8; 16],
    #[serde(with = "serde_bytes", skip_serializing_if = "Option::is_none")]
    request: Option<&'a [u8]>,
    #[serde(rename = "webAuthNPara", skip_serializing_if = "Option::is_none")]
    web_authn_para: Option<WebAuthnParameters>,
}

// Windows authenticator selection and verification settings. This prototype requires
// user verification and does not send clientDataJSON.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebAuthnParameters {
    wnd: u32,
    attachment: u32,
    require_resident: bool,
    prefer_resident: bool,
    user_verification: u32,
    attestation_preference: u32,
    enterprise_attestation: u32,
    #[serde(with = "serde_bytes")]
    cancellation_id: [u8; 16],
}

#[derive(Deserialize)]
struct ResponseEnvelope {
    status: Option<u32>,
    #[serde(default, with = "serde_bytes")]
    response: Option<Vec<u8>>,
}

pub fn api_version_request() -> Vec<u8> {
    encode(&Request {
        command: COMMAND_API_VERSION,
        flags: 0,
        timeout: 0,
        transaction_id: [0; 16],
        request: None,
        web_authn_para: None,
    })
}

// The GUIDs that identify one WebAuthn request to the RDP client.
#[derive(Clone, Copy)]
pub struct OperationIds {
    transaction: [u8; 16],
    cancellation: [u8; 16],
}

impl OperationIds {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            transaction: random_id()?,
            cancellation: random_id()?,
        })
    }
}

pub fn webauthn_request(ctap: &CtapRequest, timeout_ms: u32, ids: &OperationIds) -> Vec<u8> {
    encode(&Request {
        command: COMMAND_WEBAUTHN,
        flags: WEBAUTHN_FLAGS,
        timeout: timeout_ms,
        transaction_id: ids.transaction,
        request: Some(ctap.bytes),
        web_authn_para: Some(WebAuthnParameters {
            wnd: 0,
            attachment: 0,
            require_resident: ctap.resident_key,
            prefer_resident: false,
            user_verification: 1,
            attestation_preference: 1,
            enterprise_attestation: 0,
            cancellation_id: ids.cancellation,
        }),
    })
}

// Asks the RDP client to cancel a WebAuthn request, identified the way Windows'
// WebAuthNCancelCurrentOperation identifies it: by its cancellation ID. The cancel
// is its own transaction.
pub fn cancel_request(ids: &OperationIds) -> io::Result<Vec<u8>> {
    Ok(encode(&Request {
        command: COMMAND_CANCEL,
        flags: 0,
        timeout: 0,
        transaction_id: random_id()?,
        request: Some(&ids.cancellation),
        web_authn_para: None,
    }))
}

fn encode(request: &Request) -> Vec<u8> {
    let mut bytes = Vec::new();
    ciborium::into_writer(request, &mut bytes).expect("request serializes");
    bytes
}

fn random_id() -> io::Result<[u8; 16]> {
    let mut id = [0; 16];
    let mut filled = 0;
    while filled < id.len() {
        match rustix::rand::getrandom(&mut id[filled..], rustix::rand::GetRandomFlags::empty()) {
            Ok(count) => filled += count,
            Err(rustix::io::Errno::INTR) => (),
            Err(error) => return Err(error.into()),
        }
    }
    Ok(id)
}

// A CTAP request eligible for forwarding: user verification required, no silent
// requests, and no extensions or PIN/UV auth parameters.
pub struct CtapRequest<'a> {
    bytes: &'a [u8],
    rp_id: String,
    resident_key: bool,
    credentials: Vec<String>,
    with_transports: usize,
}

// The request parameters the relay understands. CTAP keys them by small integers
// whose meaning depends on the command.
#[derive(Clone, Copy)]
enum Parameter {
    ClientDataHash,
    // getAssertion names the RP by ID; makeCredential sends an rp map with an id.
    RpId,
    Rp,
    // The excludeList or allowList of credential descriptors.
    Credentials,
    Options,
    // Forwarded to Windows without inspection.
    Passed,
}

impl Parameter {
    // Returns None for parameters the relay rejects: extensions, PIN/UV auth, and
    // anything newer.
    #[rustfmt::skip]
    fn from_key(command: u8, key: i64) -> Option<Self> {
        match (command, key) {
            (CTAP_MAKE_CREDENTIAL, 0x01) => Some(Self::ClientDataHash), // clientDataHash
            (CTAP_MAKE_CREDENTIAL, 0x02) => Some(Self::Rp),             // rp
            (CTAP_MAKE_CREDENTIAL, 0x03) => Some(Self::Passed),         // user
            (CTAP_MAKE_CREDENTIAL, 0x04) => Some(Self::Passed),         // pubKeyCredParams
            (CTAP_MAKE_CREDENTIAL, 0x05) => Some(Self::Credentials),    // excludeList
            (CTAP_MAKE_CREDENTIAL, 0x07) => Some(Self::Options),        // options
            (CTAP_GET_ASSERTION,   0x01) => Some(Self::RpId),           // rpId
            (CTAP_GET_ASSERTION,   0x02) => Some(Self::ClientDataHash), // clientDataHash
            (CTAP_GET_ASSERTION,   0x03) => Some(Self::Credentials),    // allowList
            (CTAP_GET_ASSERTION,   0x05) => Some(Self::Options),        // options
            _ => None,
        }
    }
}

impl<'a> CtapRequest<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, &'static str> {
        const MALFORMED: &str = "malformed CTAP request";
        let Some((&command @ (CTAP_MAKE_CREDENTIAL | CTAP_GET_ASSERTION), body)) =
            bytes.split_first()
        else {
            return Err("only CTAP makeCredential and getAssertion are supported");
        };
        let registration = command == CTAP_MAKE_CREDENTIAL;
        let Some(value) = decode::<Value>(body).ok().flatten() else {
            return Err(MALFORMED);
        };
        reject_duplicate_keys(&value)?;
        let Value::Map(fields) = value else {
            return Err(MALFORMED);
        };
        let mut hash = None;
        let mut rp_id = None;
        let mut resident_key = false;
        let mut credentials = Vec::new();
        let mut with_transports = 0;
        for (key, value) in fields {
            let key = key
                .as_integer()
                .and_then(|key| i64::try_from(key).ok())
                .ok_or(MALFORMED)?;
            let parameter = Parameter::from_key(command, key)
                .ok_or("CTAP extensions and advanced request fields are not supported")?;
            match parameter {
                Parameter::ClientDataHash => {
                    hash = Some(value.into_bytes().map_err(|_| MALFORMED)?)
                }
                Parameter::RpId => rp_id = Some(value.into_text().map_err(|_| MALFORMED)?),
                Parameter::Rp => {
                    for (name, value) in text_map(value)? {
                        if name == "id" {
                            rp_id = Some(value.into_text().map_err(|_| MALFORMED)?);
                        }
                    }
                }
                Parameter::Credentials => {
                    let list = value.into_array().map_err(|_| MALFORMED)?;
                    for descriptor in list {
                        for (name, value) in text_map(descriptor)? {
                            match name.as_str() {
                                "id" => credentials
                                    .push(fingerprint(&value.into_bytes().map_err(|_| MALFORMED)?)),
                                "transports" => with_transports += 1,
                                _ => (),
                            }
                        }
                    }
                }
                Parameter::Options => {
                    for (name, value) in text_map(value)? {
                        match (name.as_str(), value.as_bool()) {
                            ("up" | "uv", Some(true)) => (),
                            ("up" | "uv", Some(false)) => {
                                return Err("silent or non-verified requests are not supported")
                            }
                            ("rk", Some(rk)) if registration => resident_key = rk,
                            ("up" | "uv", None) => return Err(MALFORMED),
                            ("rk", None) if registration => return Err(MALFORMED),
                            _ => (),
                        }
                    }
                }
                Parameter::Passed => (),
            }
        }
        match (hash, rp_id) {
            (Some(hash), Some(rp_id)) if hash.len() == 32 && !rp_id.trim().is_empty() => Ok(Self {
                bytes,
                rp_id,
                resident_key,
                credentials,
                with_transports,
            }),
            _ => Err("CTAP request must contain an RP ID and a 32-byte clientDataHash"),
        }
    }

    // Logs the RP ID and credential list as length:sha256-prefix fingerprints, without
    // raw IDs.
    pub fn describe(&self) -> String {
        let list = if self.bytes[0] == CTAP_MAKE_CREDENTIAL {
            "exclude"
        } else {
            "allow"
        };
        format!(
            "ctap_command={} rp={} {list}_count={} {list}_ids=[{}] {list}_with_transports={}",
            self.bytes[0],
            self.rp_id,
            self.credentials.len(),
            self.credentials.join(","),
            self.with_transports
        )
    }
}

fn reject_duplicate_keys(value: &Value) -> Result<(), &'static str> {
    match value {
        Value::Map(fields) => {
            for (index, (key, value)) in fields.iter().enumerate() {
                if fields[..index].iter().any(|(seen, _)| seen == key) {
                    return Err("duplicate CBOR map key");
                }
                reject_duplicate_keys(key)?;
                reject_duplicate_keys(value)?;
            }
        }
        Value::Array(values) => {
            for value in values {
                reject_duplicate_keys(value)?;
            }
        }
        Value::Tag(_, value) => reject_duplicate_keys(value)?,
        _ => (),
    }
    Ok(())
}

fn text_map(value: Value) -> Result<Vec<(String, Value)>, &'static str> {
    const MALFORMED: &str = "malformed CTAP request";
    value
        .into_map()
        .map_err(|_| MALFORMED)?
        .into_iter()
        .map(|(key, value)| Ok((key.into_text().map_err(|_| MALFORMED)?, value)))
        .collect()
}

// Logs the asserted credential as length:fingerprint so it can be matched against the
// request's allow list.
pub fn describe_response(ctap: &[u8]) -> String {
    let Some((&status, body)) = ctap.split_first() else {
        return "ctap_status=none".into();
    };
    if status != 0 {
        return format!("ctap_status=0x{status:02X}");
    }
    let id = match decode::<Value>(body) {
        Ok(Some(Value::Map(fields))) => fields
            .into_iter()
            .find(|(key, _)| key.as_integer() == Some(1.into()))
            .and_then(|(_, credential)| credential.into_map().ok())
            .and_then(|credential| {
                credential
                    .into_iter()
                    .find(|(name, _)| name.as_text() == Some("id"))
            })
            .and_then(|(_, id)| id.into_bytes().ok())
            .map_or_else(|| "none".into(), |id| fingerprint(&id)),
        _ => return "assertion_unparsed".into(),
    };
    format!("assertion_id={id}")
}

fn fingerprint(id: &[u8]) -> String {
    let hash = Sha256::digest(id);
    format!(
        "{}:{:02x}{:02x}{:02x}{:02x}",
        id.len(),
        hash[0],
        hash[1],
        hash[2],
        hash[3]
    )
}

// Decodes exactly one CBOR item, or returns None if `data` ends before the item does.
fn decode<T: serde::de::DeserializeOwned>(data: &[u8]) -> Result<Option<T>, &'static str> {
    let mut rest = data;
    match ciborium::from_reader(&mut rest) {
        Ok(value) if rest.is_empty() => Ok(Some(value)),
        Ok(_) => Err("trailing data after CBOR value"),
        Err(ciborium::de::Error::Io(error)) if error.kind() == io::ErrorKind::UnexpectedEof => {
            Ok(None)
        }
        Err(_) => Err("invalid CBOR"),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Response {
    // A successful reply that carries no data, such as the reply to a cancel.
    Done,
    Version(u32),
    // A CTAP response: a status byte, then CBOR on success.
    Ctap(Vec<u8>),
    // Windows WebAuthn failed the request; the channel remains usable.
    Status(u32),
    // The channel reported a failure HRESULT. Whether more bytes follow is unknown, so
    // the caller must reopen the channel. ERROR_CANCELLED is the exception: Windows
    // sends it alone when a prompt is dismissed or cancelled.
    Hresult(u32),
}

#[derive(Clone, Copy)]
pub enum Expect {
    Empty,
    Version,
    Ctap,
}

// Reassembles one response at a time. chansrv relays channel data as a byte stream
// without message boundaries, so the end of a response is found by parsing it.
#[derive(Default)]
pub struct Receiver {
    data: Vec<u8>,
}

impl Receiver {
    pub fn is_idle(&self) -> bool {
        self.data.is_empty()
    }

    pub fn read(&mut self, input: &mut impl Read, expect: Expect) -> io::Result<Option<Response>> {
        let mut chunk = [0; 8192];
        let count = input.read(&mut chunk)?;
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "WebAuthN_Channel closed",
            ));
        }
        self.data.extend_from_slice(&chunk[..count]);
        if self.data.len() > MAX_RESPONSE {
            return Err(invalid("WebAuthN_Channel response too large"));
        }
        let response = parse_response(&self.data, expect)?;
        if response.is_some() {
            self.data.clear();
        }
        Ok(response)
    }
}

fn parse_response(data: &[u8], expect: Expect) -> io::Result<Option<Response>> {
    let Some((hresult, body)) = data.split_first_chunk::<4>() else {
        return Ok(None);
    };
    match (u32::from_le_bytes(*hresult), expect) {
        (0, Expect::Empty) if body.is_empty() => Ok(Some(Response::Done)),
        (0, Expect::Empty) => Err(invalid("trailing data after an empty reply")),
        (0, Expect::Version) => match body.len() {
            0..4 => Ok(None),
            4 => Ok(Some(Response::Version(u32::from_le_bytes(
                body.try_into().expect("four bytes"),
            )))),
            _ => Err(invalid("trailing data after API version")),
        },
        (0, Expect::Ctap) if body.is_empty() => Ok(None),
        (0, Expect::Ctap) => {
            let Some(envelope) = decode::<ResponseEnvelope>(body).map_err(invalid)? else {
                return Ok(None);
            };
            match (envelope.status, envelope.response) {
                (None, _) => Err(invalid("MS-RDPEWA response is missing its status")),
                (Some(0), Some(ctap)) if (1..=MAX_MESSAGE).contains(&ctap.len()) => {
                    Ok(Some(Response::Ctap(ctap)))
                }
                (Some(0), _) => Err(invalid("invalid or oversized CTAP response")),
                (Some(status), _) => Ok(Some(Response::Status(status))),
            }
        }
        (ERROR_CANCELLED, Expect::Ctap) if !body.is_empty() => {
            Err(invalid("trailing data after ERROR_CANCELLED"))
        }
        (code, _) => Ok(Some(Response::Hresult(code))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chansrv_peer_must_match_session_uid() {
        let (stream, _peer) = UnixStream::pair().unwrap();
        let uid = rustix::process::geteuid().as_raw();
        check_peer_uid(&stream, uid).unwrap();
        let error = check_peer_uid(&stream, uid ^ 1).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }

    fn reassemble(stream: &[u8], chunk: usize, expect: Expect) -> io::Result<Option<Response>> {
        let mut receiver = Receiver::default();
        let mut response = None;
        for piece in stream.chunks(chunk) {
            assert!(response.is_none(), "response completed early");
            response = receiver.read(&mut &piece[..], expect)?;
        }
        Ok(response)
    }

    fn envelope(status: u32, response: &[u8]) -> Vec<u8> {
        let mut bytes = 0u32.to_le_bytes().to_vec();
        let map = Value::Map(vec![
            (Value::Text("status".into()), Value::Integer(status.into())),
            (Value::Text("extra".into()), Value::Bool(true)),
            (
                Value::Text("response".into()),
                Value::Bytes(response.to_vec()),
            ),
        ]);
        ciborium::into_writer(&map, &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn reassembles_responses_split_across_reads() {
        let ctap = [&[0][..], &[0xa1, 0x01, 0x59, 0x0f, 0xa0], &[7; 4000]].concat();
        let stream = envelope(0, &ctap);
        for chunk in [1, 7, 1600, stream.len()] {
            assert_eq!(
                reassemble(&stream, chunk, Expect::Ctap).unwrap(),
                Some(Response::Ctap(ctap.clone()))
            );
        }
        let version = [0, 0, 0, 0, 9, 0, 0, 0];
        assert_eq!(
            reassemble(&version, 3, Expect::Version).unwrap(),
            Some(Response::Version(9))
        );
    }

    #[test]
    fn reports_failures_and_rejects_bad_envelopes() {
        assert_eq!(
            reassemble(&envelope(0x8009_0036, &[]), 5, Expect::Ctap).unwrap(),
            Some(Response::Status(0x8009_0036))
        );
        assert_eq!(
            reassemble(&0x8000_4005u32.to_le_bytes(), 4, Expect::Ctap).unwrap(),
            Some(Response::Hresult(0x8000_4005))
        );
        let mut trailing_cancel = ERROR_CANCELLED.to_le_bytes().to_vec();
        trailing_cancel.extend_from_slice(&[0x01, 0x02]);
        assert!(reassemble(&trailing_cancel, trailing_cancel.len(), Expect::Ctap).is_err());
        let mut trailing = envelope(0, &[0]);
        trailing.push(0);
        assert!(reassemble(&trailing, trailing.len(), Expect::Ctap).is_err());
        assert!(reassemble(&envelope(0, &[]), 64, Expect::Ctap).is_err());
    }

    fn assertion(options: Vec<(Value, Value)>, extra: Option<(Value, Value)>) -> Vec<u8> {
        let mut fields = vec![
            (Value::Integer(1.into()), Value::Text("example.com".into())),
            (Value::Integer(2.into()), Value::Bytes(vec![0; 32])),
            (
                Value::Integer(3.into()),
                Value::Array(vec![Value::Map(vec![
                    (Value::Text("type".into()), Value::Text("public-key".into())),
                    (Value::Text("id".into()), Value::Bytes(vec![1, 2, 3])),
                    (Value::Text("transports".into()), Value::Array(vec![])),
                ])]),
            ),
            (Value::Integer(5.into()), Value::Map(options)),
        ];
        fields.extend(extra);
        let mut bytes = vec![2];
        ciborium::into_writer(&Value::Map(fields), &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn rejects_silent_extended_and_malformed_requests() {
        let uv = |value| vec![(Value::Text("uv".into()), Value::Bool(value))];
        let request = assertion(uv(true), None);
        let parsed = CtapRequest::parse(&request).unwrap();
        assert_eq!(
            parsed.describe(),
            "ctap_command=2 rp=example.com allow_count=1 \
             allow_ids=[3:039058c6] allow_with_transports=1"
        );
        assert!(CtapRequest::parse(&assertion(uv(false), None)).is_err());
        let extension = (Value::Integer(4.into()), Value::Map(vec![]));
        assert!(CtapRequest::parse(&assertion(uv(true), Some(extension))).is_err());
        assert!(CtapRequest::parse(&request[..request.len() - 1]).is_err());
        assert!(CtapRequest::parse(&[4]).is_err());
    }

    #[test]
    fn rejects_duplicate_top_level_and_nested_cbor_keys() {
        let duplicate_rp_id = (
            Value::Integer(1.into()),
            Value::Text("other.example".into()),
        );
        assert!(CtapRequest::parse(&assertion(
            vec![(Value::Text("uv".into()), Value::Bool(true))],
            Some(duplicate_rp_id)
        ))
        .is_err());

        let duplicate_options = vec![
            (Value::Text("uv".into()), Value::Bool(true)),
            (Value::Text("uv".into()), Value::Bool(true)),
        ];
        assert!(CtapRequest::parse(&assertion(duplicate_options, None)).is_err());
    }
}
