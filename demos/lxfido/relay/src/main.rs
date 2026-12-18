//! lxfido-relay: the unprivileged per-user half of lxfido on Linux. It connects to the
//! broker's UHID device, answers CTAPHID framing and GetInfo locally, and forwards
//! CTAP requests to Windows WebAuthn, sending keepalives while the user completes the
//! prompt. It talks directly to the RDP client over WebAuthN_Channel.

mod ctap;
mod hid;
mod rdpewa;

use std::env;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec};
use rustix::fs::FlockOperation;
use rustix::io::Errno;
use zerocopy::IntoBytes;

const BROKER_SOCKET: &str = "/run/lxfido-uhid-broker.sock";
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(12);
const XRDP_RETRY_INTERVAL: Duration = Duration::from_secs(3);
const KEEPALIVE_INTERVAL: Duration = Duration::from_millis(100);
const TRANSPORT_GRACE: Duration = Duration::from_secs(8);
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);
const HID_ERROR_LOG_INTERVAL: Duration = Duration::from_secs(1);

struct Operation {
    cid: u32,
    id: u64,
    ids: rdpewa::OperationIds,
    deadline: Instant,
    next_keepalive: Instant,
    discard: bool,
}

impl Operation {
    fn hid_busy_cid(&self) -> Option<u32> {
        (!self.discard).then_some(self.cid)
    }

    // Stops answering the HID client and asks the RDP client to close its prompt. The
    // reply to the original request still arrives on the main channel and is dropped.
    fn abandon(&mut self, display: u32, reason: &str) {
        self.discard = true;
        eprintln!("proxy_abandoned id={} reason={reason}", self.id);
        let (id, ids) = (self.id, self.ids);
        thread::spawn(move || match send_cancel(display, &ids) {
            Ok(()) => eprintln!("proxy_cancel id={id} result=ok"),
            Err(error) => eprintln!("proxy_cancel id={id} result=\"{error}\""),
        });
    }
}

// Sends a cancel on its own WebAuthN_Channel instance so that its reply can't
// interleave with the reply to the request it cancels.
fn send_cancel(display: u32, ids: &rdpewa::OperationIds) -> io::Result<()> {
    let mut stream = rdpewa::open(display)?;
    send_request(&mut stream, &rdpewa::cancel_request(ids)?)?;
    let mut receiver = rdpewa::Receiver::default();
    let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
    loop {
        let ready = poll_one(&stream, PollFlags::IN, deadline)?;
        if !ready.contains(PollFlags::IN) {
            return Err(if ready.contains(PollFlags::HUP) {
                io::ErrorKind::UnexpectedEof.into()
            } else {
                timed_out("no reply to WebAuthN_Channel cancel")
            });
        }
        match receiver.read(&mut stream, rdpewa::Expect::Empty) {
            Ok(None) => (),
            Ok(Some(rdpewa::Response::Done)) => return Ok(()),
            Ok(Some(rdpewa::Response::Hresult(code))) => {
                return Err(io::Error::other(format!("HRESULT 0x{code:08X}")))
            }
            Ok(Some(_)) => return Err(ctap::invalid("unexpected reply to cancel")),
            Err(error) if retryable(&error) => (),
            Err(error) => return Err(error),
        }
    }
}

struct Channel {
    stream: UnixStream,
    receiver: rdpewa::Receiver,
    trace_webauthn: bool,
}

impl Channel {
    fn open(display: u32, trace_webauthn: bool) -> io::Result<Self> {
        Ok(Self {
            stream: rdpewa::open(display)?,
            receiver: rdpewa::Receiver::default(),
            trace_webauthn,
        })
    }

    fn handshake(&mut self) -> io::Result<u32> {
        send_request(&mut self.stream, &rdpewa::api_version_request())?;
        let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
        while Instant::now() < deadline {
            let ready = poll_one(&self.stream, PollFlags::IN, deadline)?;
            if ready.contains(PollFlags::IN) {
                match self.read_version() {
                    Ok(Some(version)) => return Ok(version),
                    Ok(None) => (),
                    Err(error) if retryable(&error) => (),
                    Err(error) => return Err(error),
                }
            } else if ready.contains(PollFlags::HUP) {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Windows closed the connection during the version handshake",
                ));
            }
        }
        Err(timed_out("Windows version handshake timed out"))
    }

    fn read_version(&mut self) -> io::Result<Option<u32>> {
        match self
            .receiver
            .read(&mut self.stream, rdpewa::Expect::Version)?
        {
            None => Ok(None),
            Some(rdpewa::Response::Version(0)) => {
                Err(ctap::invalid("WebAuthN_Channel reported API version 0"))
            }
            Some(rdpewa::Response::Version(version)) => Ok(Some(version)),
            Some(rdpewa::Response::Hresult(code)) => Err(io::Error::other(format!(
                "WebAuthN_Channel version request failed: HRESULT 0x{code:08X}"
            ))),
            Some(_) => Err(ctap::invalid("unexpected WebAuthN_Channel version reply")),
        }
    }

    fn send_ctap(&mut self, id: u64, message: &[u8]) -> io::Result<Option<rdpewa::OperationIds>> {
        let (message, ids) = match rdpewa::CtapRequest::parse(message) {
            Ok(request) => {
                if self.trace_webauthn {
                    eprintln!("request_detail id={id} {}", request.describe());
                }
                let ids = rdpewa::OperationIds::new()?;
                (
                    rdpewa::webauthn_request(&request, ctap::OPERATION_TIMEOUT_MS, &ids),
                    ids,
                )
            }
            Err(reason) => {
                eprintln!("proxy_rejected id={id} reason=\"{reason}\"");
                return Ok(None);
            }
        };
        send_request(&mut self.stream, &message)?;
        Ok(Some(ids))
    }

    // Returns the CTAP response to request `id` once all of it has arrived.
    fn read_ctap(&mut self, id: u64) -> io::Result<Option<Vec<u8>>> {
        match self.receiver.read(&mut self.stream, rdpewa::Expect::Ctap)? {
            None => Ok(None),
            Some(rdpewa::Response::Ctap(response)) => {
                if self.trace_webauthn {
                    eprintln!(
                        "response_detail id={id} {}",
                        rdpewa::describe_response(&response)
                    );
                }
                Ok(Some(response))
            }
            Some(rdpewa::Response::Status(
                rdpewa::NTE_USER_CANCELLED | rdpewa::ERROR_CANCELLED,
            )) => {
                eprintln!("proxy_operation_cancelled id={id}");
                Ok(Some(vec![ctap::CTAP_OPERATION_DENIED]))
            }
            Some(rdpewa::Response::Status(code)) => {
                eprintln!("proxy_operation_error id={id} hresult=0x{code:08X}");
                Ok(Some(vec![ctap::CTAP_OTHER]))
            }
            // The user dismissed the prompt or the relay cancelled the request. Windows
            // sends just the HRESULT, so the channel stays in step.
            Some(rdpewa::Response::Hresult(rdpewa::ERROR_CANCELLED)) => {
                eprintln!("proxy_operation_cancelled id={id}");
                Ok(Some(vec![ctap::CTAP_OPERATION_DENIED]))
            }
            Some(rdpewa::Response::Hresult(code)) => {
                eprintln!("proxy_operation_error id={id} channel_hresult=0x{code:08X}");
                // A failed response may still have bytes in flight. Drop the
                // connection; the supervisor will reopen and handshake again.
                Err(io::Error::other(format!(
                    "WebAuthN_Channel HRESULT 0x{code:08X}"
                )))
            }
            Some(_) => Err(ctap::invalid("unexpected WebAuthN_Channel reply")),
        }
    }
}

fn run(display: u32, mut backend: Channel, mut broker: UnixStream) -> io::Result<()> {
    let trace_hid = env::var_os("LXFIDO_TRACE_HID").is_some_and(|value| value == "1");
    let mut reports = hid::Receiver::default();
    let mut report = [0; hid::REPORT_SIZE];
    let mut filled = 0;
    let mut operation: Option<Operation> = None;
    let mut next_id = 1u64;
    let mut next_hid_error_log = Instant::now();
    loop {
        let now = Instant::now();
        if let Some(error) = reports.expire(now) {
            eprintln!("hid_message_timeout cid=0x{:08X}", error.cid);
            hid::send_error(&mut broker, error)?;
        }
        if let Some(active) = &mut operation {
            if now >= active.deadline {
                return Err(timed_out("Windows proxy operation timed out"));
            }
            if !active.discard && now >= active.next_keepalive {
                hid::send(
                    &mut broker,
                    active.cid,
                    hid::Command::Keepalive,
                    &[hid::KEEPALIVE_PROCESSING],
                )?;
                active.next_keepalive = now + KEEPALIVE_INTERVAL;
            }
        }
        let deadline = reports
            .deadline()
            .into_iter()
            .chain(operation.as_ref().map(|active| {
                if active.discard {
                    active.deadline
                } else {
                    active.deadline.min(active.next_keepalive)
                }
            }))
            .min();
        let mut wait = [
            PollFd::new(&backend.stream, PollFlags::IN),
            PollFd::new(&broker, PollFlags::IN),
        ];
        poll(&mut wait, deadline)?;
        let (proxy_ready, broker_ready) = (wait[0].revents(), wait[1].revents());
        if proxy_ready.contains(PollFlags::HUP) && !proxy_ready.contains(PollFlags::IN) {
            return proxy_closed(operation.is_some() || !backend.receiver.is_idle());
        }
        check_poll(proxy_ready | broker_ready)?;
        if broker_ready.contains(PollFlags::HUP) {
            return Err(io::Error::other("HID broker disconnected"));
        }

        if broker_ready.contains(PollFlags::IN) {
            let count = match broker.read(&mut report[filled..]) {
                Err(error) if retryable(&error) => 0,
                result => {
                    let count = result?;
                    if count == 0 {
                        return Err(io::Error::other("HID broker disconnected"));
                    }
                    count
                }
            };
            filled += count;
            if filled == hid::REPORT_SIZE {
                filled = 0;
                let message = reports.accept(
                    &report,
                    operation.as_ref().and_then(Operation::hid_busy_cid),
                    Instant::now(),
                );
                match message {
                    Ok(Some(message)) => {
                        let cid = message.cid;
                        if trace_hid {
                            log_hid_request(&message);
                        }
                        match message.cmd {
                            hid::Command::Init => {
                                if let Some(active) =
                                    operation.as_mut().filter(|op| op.cid == cid && !op.discard)
                                {
                                    active.abandon(display, "hid_init");
                                }
                                match reports.init_reply(&message) {
                                    Ok(reply) => hid::send(
                                        &mut broker,
                                        cid,
                                        hid::Command::Init,
                                        reply.as_bytes(),
                                    )?,
                                    Err(code) => {
                                        send_hid_error(
                                            &mut broker,
                                            hid::HidError { cid, code },
                                            &mut next_hid_error_log,
                                        )?;
                                    }
                                }
                            }
                            hid::Command::Cancel => {
                                if let Some(active) =
                                    operation.as_mut().filter(|op| op.cid == cid && !op.discard)
                                {
                                    // Drain the Windows reply before reusing its stream.
                                    active.abandon(display, "hid_cancel");
                                    hid::send(
                                        &mut broker,
                                        cid,
                                        hid::Command::Cbor,
                                        &[ctap::CTAP_KEEPALIVE_CANCEL],
                                    )?;
                                }
                            }
                            hid::Command::Ping => {
                                hid::send(&mut broker, cid, hid::Command::Ping, &message.data)?
                            }
                            hid::Command::Cbor => match message.data.as_slice() {
                                [ctap::CTAP_GET_INFO] => hid::send(
                                    &mut broker,
                                    cid,
                                    hid::Command::Cbor,
                                    &ctap::get_info_response(),
                                )?,
                                [ctap::CTAP_MAKE_CREDENTIAL | ctap::CTAP_GET_ASSERTION, _, ..] => {
                                    if proxy_request_busy(operation.as_ref()) {
                                        send_hid_error(
                                            &mut broker,
                                            hid::HidError {
                                                cid,
                                                code: hid::ErrorCode::ChannelBusy,
                                            },
                                            &mut next_hid_error_log,
                                        )?;
                                        continue;
                                    }
                                    let id = next_id;
                                    next_id += 1;
                                    eprintln!(
                                        "proxy_request id={id} ctap_command={}",
                                        message.data[0]
                                    );
                                    if let Some(ids) = backend.send_ctap(id, &message.data)? {
                                        let now = Instant::now();
                                        operation = Some(Operation {
                                            cid,
                                            id,
                                            ids,
                                            discard: false,
                                            deadline: now
                                                + Duration::from_millis(
                                                    ctap::OPERATION_TIMEOUT_MS.into(),
                                                )
                                                + TRANSPORT_GRACE,
                                            next_keepalive: now + KEEPALIVE_INTERVAL,
                                        });
                                    } else {
                                        hid::send(
                                            &mut broker,
                                            cid,
                                            hid::Command::Cbor,
                                            &[ctap::CTAP_INVALID_PARAMETER],
                                        )?;
                                    }
                                }
                                []
                                | [ctap::CTAP_MAKE_CREDENTIAL
                                | ctap::CTAP_GET_ASSERTION
                                | ctap::CTAP_GET_INFO, ..] => hid::send(
                                    &mut broker,
                                    cid,
                                    hid::Command::Cbor,
                                    &[ctap::CTAP_INVALID_LENGTH],
                                )?,
                                _ => hid::send(
                                    &mut broker,
                                    cid,
                                    hid::Command::Cbor,
                                    &[ctap::CTAP_INVALID_COMMAND],
                                )?,
                            },
                            _ => return Err(ctap::invalid("unexpected internal HID command")),
                        }
                    }
                    Ok(None) => (),
                    Err(error) => {
                        send_hid_error(&mut broker, error, &mut next_hid_error_log)?;
                    }
                }
            }
        }
        if proxy_ready.contains(PollFlags::IN) {
            let id = operation.as_ref().map_or(0, |active| active.id);
            match backend.read_ctap(id) {
                Ok(Some(response)) => {
                    let active = operation
                        .take()
                        .ok_or_else(|| ctap::invalid("unsolicited Windows reply"))?;
                    if active.discard {
                        eprintln!("proxy_reply_discarded id={}", active.id);
                    } else {
                        hid::send(&mut broker, active.cid, hid::Command::Cbor, &response)?;
                        eprintln!(
                            "proxy_reply id={} ctap_status=0x{:02X}",
                            active.id, response[0]
                        );
                    }
                }
                Ok(None) => (),
                Err(error) if retryable(&error) => (),
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
                    return proxy_closed(operation.is_some() || !backend.receiver.is_idle());
                }
                Err(error) => return Err(error),
            }
        }
    }
}

fn log_hid_request(message: &hid::Message) {
    use hid::Command;
    let cid = message.cid;
    match (message.cmd, message.data.first()) {
        (Command::Init, _) => eprintln!("hid_init cid=0x{cid:08X}"),
        (Command::Ping, _) => eprintln!("hid_ping cid=0x{cid:08X}"),
        (Command::Cancel, _) => eprintln!("hid_cancel cid=0x{cid:08X}"),
        (Command::Cbor, Some(&ctap::CTAP_GET_INFO)) if message.data.len() == 1 => {
            eprintln!("hid_get_info cid=0x{cid:08X}");
        }
        (Command::Cbor, Some(command)) => {
            eprintln!("hid_cbor cid=0x{cid:08X} ctap_command=0x{command:02X}");
        }
        (Command::Cbor, None) => eprintln!("hid_cbor_empty cid=0x{cid:08X}"),
        _ => (),
    }
}

fn proxy_request_busy(operation: Option<&Operation>) -> bool {
    operation.is_some()
}

fn send_hid_error(
    broker: &mut UnixStream,
    error: hid::HidError,
    next_log: &mut Instant,
) -> io::Result<()> {
    let now = Instant::now();
    if error.code != hid::ErrorCode::ChannelBusy && now >= *next_log {
        eprintln!(
            "hid_error cid=0x{:08X} code=0x{:02X}",
            error.cid, error.code as u8
        );
        *next_log = now + HID_ERROR_LOG_INTERVAL;
    }
    hid::send_error(broker, error)
}

fn proxy_closed(active: bool) -> io::Result<()> {
    if active {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Windows closed the connection during an operation",
        ));
    }
    eprintln!("proxy_disconnected");
    Ok(())
}

fn connect_session(
    broker_path: &Path,
    display: u32,
    trace_webauthn: bool,
) -> io::Result<Option<(Channel, UnixStream)>> {
    let broker_unavailable = |error: io::Error| {
        let message = format!("cannot use {}: {error}", broker_path.display());
        if error.kind() == io::ErrorKind::PermissionDenied {
            eprintln!("xrdp_disabled: {message}");
            Ok(None)
        } else {
            Err(io::Error::new(error.kind(), message))
        }
    };
    // Don't open WebAuthN_Channel for users who can't connect to the broker.
    if let Err(error) = rustix::fs::access(broker_path, rustix::fs::Access::WRITE_OK) {
        return broker_unavailable(error.into());
    }
    let mut backend = Channel::open(display, trace_webauthn)?;
    let version = backend.handshake()?;
    let broker = match UnixStream::connect(broker_path) {
        Ok(broker) => broker,
        Err(error) => return broker_unavailable(error),
    };
    broker.set_write_timeout(Some(WRITE_TIMEOUT))?;
    eprintln!("proxy_connected api_version={version}");
    eprintln!("broker_connected");
    Ok(Some((backend, broker)))
}

// Serves the xrdp session named by DISPLAY until the desktop session that started
// the relay exits. The virtual key exists only while the RDP client is connected and
// accepts WebAuthN_Channel.
fn run_xrdp(broker_path: &Path) -> io::Result<()> {
    let display = env::var("DISPLAY")
        .ok()
        .as_deref()
        .and_then(rdpewa::display_number);
    let Some(display) =
        display.filter(|_| env::var_os("XRDP_SESSION").is_some_and(|value| value == "1"))
    else {
        eprintln!("xrdp_absent: DISPLAY is not an xrdp session");
        return Ok(());
    };
    let Some(_lock) = lock_display(display)? else {
        eprintln!("xrdp_already_served display={display}");
        return Ok(());
    };
    // Autostart runs the relay as a child of the desktop session; leave with it.
    rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::TERM))?;
    eprintln!("xrdp_session display={display}");
    let trace_webauthn = env::var_os("LXFIDO_TRACE_WEBAUTHN").is_some_and(|value| value == "1");
    let mut last_error = String::new();
    loop {
        let result = match connect_session(broker_path, display, trace_webauthn) {
            Ok(Some((backend, broker))) => run(display, backend, broker),
            Ok(None) => return Ok(()),
            Err(error) => Err(error),
        };
        match result {
            Ok(()) => last_error.clear(),
            Err(error) => {
                let message = error.to_string();
                if message != last_error {
                    eprintln!("xrdp_unavailable: {message}");
                    last_error = message;
                }
            }
        }
        thread::sleep(XRDP_RETRY_INTERVAL);
    }
}

// Takes a per-display lock so that only one relay serves each xrdp session.
fn lock_display(display: u32) -> io::Result<Option<File>> {
    let dir = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(dir.join(format!("lxfido-xrdp-{display}.lock")))?;
    match rustix::fs::flock(&lock, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(Some(lock)),
        Err(Errno::WOULDBLOCK) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

// Writes a whole request to a nonblocking stream, waiting briefly if it is full.
fn send_request(output: &mut UnixStream, mut message: &[u8]) -> io::Result<()> {
    let deadline = Instant::now() + WRITE_TIMEOUT;
    while !message.is_empty() {
        if Instant::now() >= deadline {
            return Err(timed_out("Windows is not reading requests"));
        }
        match output.write(message) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => message = &message[count..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => (),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if poll_one(output, PollFlags::OUT, deadline)?.contains(PollFlags::HUP) {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn poll_one(fd: &impl AsFd, events: PollFlags, deadline: Instant) -> io::Result<PollFlags> {
    let mut wait = [PollFd::new(fd, events)];
    poll(&mut wait, Some(deadline))?;
    let ready = wait[0].revents();
    check_poll(ready)?;
    Ok(ready)
}

fn poll(fds: &mut [PollFd], deadline: Option<Instant>) -> io::Result<()> {
    loop {
        let timeout = deadline
            .map(|until| Timespec::try_from(until.saturating_duration_since(Instant::now())))
            .transpose()
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        match rustix::event::poll(fds, timeout.as_ref()) {
            Err(Errno::INTR) => continue,
            result => return Ok(result.map(drop)?),
        }
    }
}

fn check_poll(ready: PollFlags) -> io::Result<()> {
    if ready.intersects(PollFlags::ERR | PollFlags::NVAL) {
        return Err(io::Error::other("peer transport poll failed"));
    }
    Ok(())
}

fn retryable(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

fn timed_out(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, message)
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let path = match args.as_slice() {
        [] => Path::new(BROKER_SOCKET),
        [flag, path] if flag == "--broker-socket" => Path::new(path),
        _ => {
            eprintln!("Usage: lxfido-relay [--broker-socket PATH]");
            return ExitCode::from(2);
        }
    };
    if rustix::process::geteuid().is_root() {
        eprintln!("peer_error: run lxfido-relay as your own user, without sudo");
        return ExitCode::FAILURE;
    }
    match run_xrdp(path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("peer_error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ciborium::Value;

    #[test]
    fn discarded_operation_allows_local_hid_but_blocks_proxy_requests() {
        let now = Instant::now();
        let mut operation = Operation {
            cid: 7,
            id: 1,
            ids: rdpewa::OperationIds::new().unwrap(),
            deadline: now + Duration::from_secs(1),
            next_keepalive: now,
            discard: false,
        };
        assert_eq!(operation.hid_busy_cid(), Some(7));
        assert!(proxy_request_busy(Some(&operation)));

        operation.discard = true;
        assert_eq!(operation.hid_busy_cid(), None);
        assert!(proxy_request_busy(Some(&operation)));
        assert!(!proxy_request_busy(None));
    }

    #[test]
    fn cancellation_envelopes_return_operation_denied_without_reset() {
        let (stream, mut peer) = UnixStream::pair().unwrap();
        let mut channel = Channel {
            stream,
            receiver: rdpewa::Receiver::default(),
            trace_webauthn: false,
        };
        for (status, expected) in [
            (rdpewa::NTE_USER_CANCELLED, ctap::CTAP_OPERATION_DENIED),
            (rdpewa::ERROR_CANCELLED, ctap::CTAP_OPERATION_DENIED),
            (0x8000_4005, ctap::CTAP_OTHER),
        ] {
            let mut reply = 0u32.to_le_bytes().to_vec();
            let envelope = Value::Map(vec![(
                Value::Text("status".into()),
                Value::Integer(status.into()),
            )]);
            ciborium::into_writer(&envelope, &mut reply).unwrap();
            peer.write_all(&reply).unwrap();
            assert_eq!(channel.read_ctap(1).unwrap(), Some(vec![expected]));
        }

        peer.write_all(&rdpewa::ERROR_CANCELLED.to_le_bytes())
            .unwrap();
        assert_eq!(
            channel.read_ctap(2).unwrap(),
            Some(vec![ctap::CTAP_OPERATION_DENIED])
        );
        let mut next_reply = 0u32.to_le_bytes().to_vec();
        let envelope = Value::Map(vec![
            (Value::Text("status".into()), Value::Integer(0.into())),
            (Value::Text("response".into()), Value::Bytes(vec![0])),
        ]);
        ciborium::into_writer(&envelope, &mut next_reply).unwrap();
        peer.write_all(&next_reply).unwrap();
        assert_eq!(channel.read_ctap(3).unwrap(), Some(vec![0]));
    }
}
