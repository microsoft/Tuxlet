//! CTAPHID transport (FIDO CTAP 2.1, section 11.2): packet layouts, message
//! fragmentation, and the receive state machine that reassembles requests, allocates
//! channels, and reports transport errors.

use std::io::{self, Write};
use std::time::{Duration, Instant};

use zerocopy::byteorder::big_endian::{U16, U32};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

pub const REPORT_SIZE: usize = 64;
pub const MAX_MESSAGE: usize = 4096;
const INIT_DATA: usize = REPORT_SIZE - 7;
const CONT_DATA: usize = REPORT_SIZE - 5;
const TYPE_INIT: u8 = 0x80;
const BROADCAST: u32 = u32::MAX;
const MESSAGE_TIMEOUT: Duration = Duration::from_secs(3);
pub const KEEPALIVE_PROCESSING: u8 = 1;

pub type Report = [u8; REPORT_SIZE];

// CTAPHID commands, with the initialization-packet bit set (CTAP 2.1 section 11.2.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    Ping = 0x81,
    Init = 0x86,
    Cbor = 0x90,
    Cancel = 0x91,
    Keepalive = 0xbb,
    Error = 0xbf,
}

impl Command {
    fn from_byte(value: u8) -> Option<Self> {
        Some(match value {
            0x81 => Self::Ping,
            0x86 => Self::Init,
            0x90 => Self::Cbor,
            0x91 => Self::Cancel,
            0xbb => Self::Keepalive,
            0xbf => Self::Error,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ErrorCode {
    InvalidCmd = 0x01,
    InvalidLen = 0x03,
    InvalidSeq = 0x04,
    MsgTimeout = 0x05,
    ChannelBusy = 0x06,
    InvalidChannel = 0x0b,
    Other = 0x7f,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HidError {
    pub cid: u32,
    pub code: ErrorCode,
}

// Packet layouts from CTAP 2.1 section 11.2.4.
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C)]
struct InitPacket {
    cid: U32,
    cmd: u8,
    bcnt: U16,
    data: [u8; INIT_DATA],
}

#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C)]
struct ContPacket {
    cid: U32,
    seq: u8,
    data: [u8; CONT_DATA],
}

// CTAPHID_INIT response payload (CTAP 2.1 section 11.2.9.1.3).
#[derive(IntoBytes, Immutable, Unaligned)]
#[repr(C)]
pub struct InitResponse {
    nonce: [u8; 8],
    cid: U32,
    protocol_version: u8,
    major: u8,
    minor: u8,
    build: u8,
    capabilities: u8,
}

const CAPABILITY_CBOR: u8 = 0x04;
const CAPABILITY_NMSG: u8 = 0x08;

#[derive(Debug, PartialEq, Eq)]
pub struct Message {
    pub cid: u32,
    pub cmd: Command,
    pub data: Vec<u8>,
}

pub fn send(output: &mut impl Write, cid: u32, cmd: Command, data: &[u8]) -> io::Result<()> {
    if data.len() > MAX_MESSAGE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "HID response too large",
        ));
    }
    let (first, rest) = data.split_at(data.len().min(INIT_DATA));
    let mut init = InitPacket {
        cid: cid.into(),
        cmd: cmd as u8,
        bcnt: (data.len() as u16).into(),
        data: [0; INIT_DATA],
    };
    init.data[..first.len()].copy_from_slice(first);
    output.write_all(init.as_bytes())?;
    for (seq, chunk) in rest.chunks(CONT_DATA).enumerate() {
        let mut cont = ContPacket {
            cid: cid.into(),
            seq: seq as u8,
            data: [0; CONT_DATA],
        };
        cont.data[..chunk.len()].copy_from_slice(chunk);
        output.write_all(cont.as_bytes())?;
    }
    Ok(())
}

pub fn send_error(output: &mut impl Write, error: HidError) -> io::Result<()> {
    send(output, error.cid, Command::Error, &[error.code as u8])
}

#[derive(Default)]
pub struct Receiver {
    last_channel: u32,
    partial: Option<Partial>,
}

struct Partial {
    message: Message,
    size: usize,
    sequence: u8,
    deadline: Instant,
}

impl Receiver {
    pub fn deadline(&self) -> Option<Instant> {
        self.partial.as_ref().map(|partial| partial.deadline)
    }

    pub fn expire(&mut self, now: Instant) -> Option<HidError> {
        if self.deadline().is_some_and(|deadline| now >= deadline) {
            return self.partial.take().map(|partial| HidError {
                cid: partial.message.cid,
                code: ErrorCode::MsgTimeout,
            });
        }
        None
    }

    pub fn accept(
        &mut self,
        report: &Report,
        busy: Option<u32>,
        now: Instant,
    ) -> Result<Option<Message>, HidError> {
        let init: &InitPacket = zerocopy::transmute_ref!(report);
        let cid = init.cid.get();
        let fail = |code| Err(HidError { cid, code });
        let command = Command::from_byte(init.cmd);
        if cid == 0
            || (cid > self.last_channel && !(cid == BROADCAST && command == Some(Command::Init)))
        {
            return fail(ErrorCode::InvalidChannel);
        }
        if init.cmd & TYPE_INIT == 0
            && self
                .partial
                .as_ref()
                .is_none_or(|partial| partial.message.cid != cid)
        {
            return Ok(None);
        }
        match command {
            Some(Command::Init) => {
                if init.bcnt.get() != 8 {
                    return fail(ErrorCode::InvalidLen);
                }
                if self
                    .partial
                    .as_ref()
                    .is_some_and(|partial| partial.message.cid == cid)
                {
                    self.partial = None;
                }
                return Ok(Some(Message {
                    cid,
                    cmd: Command::Init,
                    data: init.data[..8].to_vec(),
                }));
            }
            Some(Command::Cancel) => {
                if init.bcnt.get() != 0 {
                    return fail(ErrorCode::InvalidLen);
                }
                return Ok(Some(Message {
                    cid,
                    cmd: Command::Cancel,
                    data: Vec::new(),
                }));
            }
            _ => (),
        }
        if busy.is_some() {
            return fail(ErrorCode::ChannelBusy);
        }
        if let Some(partial) = &mut self.partial {
            if partial.message.cid != cid {
                return fail(ErrorCode::ChannelBusy);
            }
            let cont: &ContPacket = zerocopy::transmute_ref!(report);
            if cont.seq != partial.sequence {
                self.partial = None;
                return fail(ErrorCode::InvalidSeq);
            }
            partial.sequence += 1;
            let take = (partial.size - partial.message.data.len()).min(CONT_DATA);
            partial.message.data.extend_from_slice(&cont.data[..take]);
            partial.deadline = now + MESSAGE_TIMEOUT;
            return if partial.message.data.len() == partial.size {
                Ok(self.partial.take().map(|partial| partial.message))
            } else {
                Ok(None)
            };
        }
        let cmd = match command {
            Some(cmd @ (Command::Ping | Command::Cbor)) => cmd,
            _ => return fail(ErrorCode::InvalidCmd),
        };
        let size = usize::from(init.bcnt.get());
        if size > MAX_MESSAGE {
            return fail(ErrorCode::InvalidLen);
        }
        let message = Message {
            cid,
            cmd,
            data: init.data[..size.min(INIT_DATA)].to_vec(),
        };
        if size <= INIT_DATA {
            return Ok(Some(message));
        }
        self.partial = Some(Partial {
            message,
            size,
            sequence: 0,
            deadline: now + MESSAGE_TIMEOUT,
        });
        Ok(None)
    }

    pub fn init_reply(&mut self, request: &Message) -> Result<InitResponse, ErrorCode> {
        let nonce = request
            .data
            .as_slice()
            .try_into()
            .map_err(|_| ErrorCode::InvalidLen)?;
        let channel = if request.cid == BROADCAST {
            if self.last_channel == BROADCAST - 1 {
                return Err(ErrorCode::Other);
            }
            self.last_channel += 1;
            self.last_channel
        } else {
            request.cid
        };
        Ok(InitResponse {
            nonce,
            cid: channel.into(),
            protocol_version: 2,
            major: 0,
            minor: 1,
            build: 0,
            capabilities: CAPABILITY_CBOR | CAPABILITY_NMSG,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_continuation_is_ignored_after_timeout_or_resync() {
        let cid = 1;
        let now = Instant::now();
        let mut receiver = Receiver {
            last_channel: cid,
            ..Receiver::default()
        };
        let mut reports = Vec::new();
        send(&mut reports, cid, Command::Ping, &[1; INIT_DATA + 1]).unwrap();
        let (init, continuation) = reports.split_first_chunk::<REPORT_SIZE>().unwrap();
        let continuation = continuation.try_into().unwrap();

        assert_eq!(receiver.accept(init, None, now), Ok(None));
        let after_timeout = now + MESSAGE_TIMEOUT;
        assert!(receiver.expire(after_timeout).is_some());
        assert_eq!(receiver.accept(continuation, None, after_timeout), Ok(None));

        assert_eq!(receiver.accept(init, None, after_timeout), Ok(None));
        let mut resync = Vec::new();
        send(&mut resync, cid, Command::Init, &[1; 8]).unwrap();
        assert!(receiver
            .accept(resync.as_slice().try_into().unwrap(), None, after_timeout)
            .unwrap()
            .is_some());
        assert_eq!(receiver.accept(continuation, None, after_timeout), Ok(None));
    }

    #[test]
    fn wrong_sequence_on_an_active_message_reports_invalid_seq() {
        let cid = 1;
        let now = Instant::now();
        let mut receiver = Receiver {
            last_channel: cid,
            ..Receiver::default()
        };
        let mut reports = Vec::new();
        send(&mut reports, cid, Command::Ping, &[1; INIT_DATA + 1]).unwrap();
        let (init, continuation) = reports.split_first_chunk::<REPORT_SIZE>().unwrap();
        let mut wrong_sequence: Report = continuation.try_into().unwrap();
        wrong_sequence[4] = 1;

        assert_eq!(receiver.accept(init, None, now), Ok(None));
        assert_eq!(
            receiver.accept(&wrong_sequence, None, now),
            Err(HidError {
                cid,
                code: ErrorCode::InvalidSeq,
            })
        );
    }
}
