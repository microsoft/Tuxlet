//! lxfido-uhid-broker: the privileged half of lxfido on Linux, started by systemd socket
//! activation. `serve` checks the connecting user, creates a per-connection UHID FIDO
//! device, and relays 64-byte HID reports between that device and the user's
//! lxfido-relay. `udev-owner` tells udev which user owns a hidraw node, so only that
//! user gets access.

mod ownership;
mod uhid;

use std::env;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use ownership::{Lease, LEASE_DIR};
use rustix::event::{poll, PollFd, PollFlags};
use rustix::io::Errno;
use uhid::{OutputEvent, Report, REPORT_SIZE};

fn connected_socket() -> io::Result<UnixStream> {
    // systemd passes the accepted socket on stdin. Own a duplicate, not stdin itself.
    Ok(UnixStream::from(rustix::io::fcntl_dupfd_cloexec(
        io::stdin(),
        3,
    )?))
}

// Not rustix::net::sockopt::socket_peercred: its UCred holds a non-zero Pid, but the
// kernel reports pid 0 for a peer outside this pid namespace.
fn peer_uid(socket: &UnixStream) -> io::Result<libc::uid_t> {
    let mut credentials = std::mem::MaybeUninit::<libc::ucred>::uninit();
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SO_PEERCRED fills the kernel's ucred for this connected AF_UNIX socket.
    let result = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            credentials.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    if size as usize != std::mem::size_of::<libc::ucred>() {
        return Err(io::Error::other("unexpected SO_PEERCRED length"));
    }
    let credentials = unsafe { credentials.assume_init() };
    if credentials.pid <= 0 || matches!(credentials.uid, 0 | u32::MAX) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "expected an unprivileged local peer",
        ));
    }
    Ok(credentials.uid)
}

fn serve(mut socket: UnixStream) -> io::Result<()> {
    // The systemd listener's owner, group, and mode are the admission policy.
    let uid = peer_uid(&socket)?;
    let lease = Lease::create(Path::new(LEASE_DIR), uid)?;
    let device = uhid::create(lease.id())?;
    eprintln!("device_created uid={uid} id={}", lease.id());
    let result = relay(&mut socket, device);
    eprintln!("device_removed uid={uid} id={}", lease.id());
    result
}

fn relay(socket: &mut UnixStream, mut device: impl Read + Write + AsFd) -> io::Result<()> {
    socket.set_nonblocking(true)?;
    let mut input = [0; REPORT_SIZE];
    let mut filled = 0;
    let mut pending: Option<(Report, usize)> = None;
    let mut next_output_error_log = Instant::now();
    loop {
        let mut peer_events = PollFlags::IN | PollFlags::RDHUP;
        let mut device_events = PollFlags::IN;
        if pending.is_some() {
            peer_events |= PollFlags::OUT;
            device_events = PollFlags::empty();
        }
        let mut wait = [
            PollFd::new(&*socket, peer_events),
            PollFd::new(&device, device_events),
        ];
        match poll(&mut wait, None) {
            Err(Errno::INTR) => continue,
            result => result?,
        };
        let (peer, uhid) = (wait[0].revents(), wait[1].revents());
        if peer.intersects(PollFlags::HUP | PollFlags::RDHUP) {
            return Ok(());
        }
        if (peer | uhid).intersects(PollFlags::ERR | PollFlags::NVAL) {
            return Err(io::Error::other("broker socket or UHID poll failed"));
        }
        if uhid.contains(PollFlags::HUP) {
            return Err(io::Error::other("UHID disconnected"));
        }
        if peer.contains(PollFlags::IN) {
            match socket.read(&mut input[filled..]) {
                Ok(0) => return Ok(()),
                Ok(size) => {
                    filled += size;
                    if filled == REPORT_SIZE {
                        uhid::input(&mut device, &input)?;
                        filled = 0;
                    }
                }
                Err(error) if retryable(&error) => (),
                Err(error) => return Err(error),
            }
        }
        if let Some((report, offset)) = pending.as_mut().filter(|_| peer.contains(PollFlags::OUT)) {
            match socket.write(&report[*offset..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(written) => {
                    *offset += written;
                    if *offset == REPORT_SIZE {
                        pending = None;
                    }
                }
                Err(error) if retryable(&error) => (),
                Err(error) => return Err(error),
            }
        }
        if uhid.contains(PollFlags::IN) {
            match uhid::output(&mut device) {
                Ok(OutputEvent::Report(report)) => pending = Some((report, 0)),
                Ok(OutputEvent::Malformed { rtype, length }) => {
                    let now = Instant::now();
                    if now >= next_output_error_log {
                        eprintln!("uhid_output_dropped report_type={rtype} report_size={length}");
                        next_output_error_log = now + Duration::from_secs(1);
                    }
                }
                Ok(OutputEvent::Ignored) => (),
                Err(error) if retryable(&error) => (),
                Err(error) => return Err(error),
            }
        }
    }
}

fn retryable(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [command] if command == "serve" => connected_socket().and_then(serve),
        [command, devpath] if command == "udev-owner" => {
            match ownership::owner_for_device(Path::new(devpath), Path::new(LEASE_DIR)) {
                Ok(Some(uid)) => {
                    println!("{uid}");
                    Ok(())
                }
                Ok(None) => return ExitCode::FAILURE,
                Err(error) => Err(error),
            }
        }

        _ => {
            eprintln!("Usage: lxfido-uhid-broker serve | udev-owner <devpath>");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("broker_error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn relay_closes_device_on_peer_disconnect() {
        let (mut peer, client) = UnixStream::pair().unwrap();
        let (device, mut kernel) = UnixStream::pair().unwrap();
        kernel
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let worker = thread::spawn(move || relay(&mut peer, device));

        drop(client);
        assert_eq!(kernel.read(&mut [0]).unwrap(), 0);
        worker.join().unwrap().unwrap();
    }
}
