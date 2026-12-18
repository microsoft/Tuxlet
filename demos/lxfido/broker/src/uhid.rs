//! The /dev/uhid interface: creates a virtual USB FIDO HID device, sends input
//! reports to it, and reads output reports, using structs that mirror linux/uhid.h.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;

use zerocopy::byteorder::native_endian::{U16, U32};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

use crate::ownership::DEVICE_NAME;

pub const REPORT_SIZE: usize = 64;
pub type Report = [u8; REPORT_SIZE];

pub enum OutputEvent {
    Report(Report),
    Malformed { rtype: u8, length: usize },
    Ignored,
}

// Event types and packed layouts from linux/uhid.h. Written events stop after their
// last used field; the kernel zero-extends short writes.
const CREATE2: u32 = 11;
const INPUT2: u32 = 12;
const OUTPUT: u32 = 6;
const GET_REPORT: u32 = 9;
const GET_REPORT_REPLY: u32 = 10;
const SET_REPORT: u32 = 13;
const SET_REPORT_REPLY: u32 = 14;
const OUTPUT_REPORT: u8 = 1;
const DATA_MAX: usize = 4096;
const EVENT_SIZE: usize = 4376; // sizeof(struct uhid_event)

// libfido2's Linux manifest skips HID devices whose bus isn't USB.
const BUS_USB: u16 = 3;

// The CTAPHID report descriptor (CTAP 2.1, section 11.2.8.1): one 64-byte input
// and one 64-byte output report in the FIDO usage page, with no report IDs.
#[rustfmt::skip]
const FIDO_DESCRIPTOR: [u8; 27] = [
    0x06, 0xd0, 0xf1,        // Usage Page (FIDO Alliance, 0xF1D0)
    0x09, 0x01,              // Usage (CTAPHID)
    0xa1, 0x01,              // Collection (Application)
    0x09, 0x20,              //   Usage (Input Report Data)
    0x15, 0x00,              //   Logical Minimum (0)
    0x26, 0xff, 0x00,        //   Logical Maximum (255)
    0x75, 0x08,              //   Report Size (8 bits)
    0x95, REPORT_SIZE as u8, //   Report Count (64)
    0x81, 0x02,              //   Input (Data, Var, Abs)
    0x09, 0x21,              //   Usage (Output Report Data)
    0x95, REPORT_SIZE as u8, //   Report Count (64)
    0x91, 0x02,              //   Output (Data, Var, Abs)
    0xc0,                    // End Collection
];

// struct uhid_create2_req, with rd_data cut to the descriptor.
#[derive(IntoBytes, Immutable, Unaligned)]
#[repr(C)]
struct Create2 {
    kind: U32,
    name: [u8; 128],
    phys: [u8; 64],
    uniq: [u8; 64],
    rd_size: U16,
    bus: U16,
    vendor: U32,
    product: U32,
    version: U32,
    country: U32,
    rd_data: [u8; FIDO_DESCRIPTOR.len()],
}

// struct uhid_input2_req, with data cut to one report.
#[derive(IntoBytes, Immutable, Unaligned)]
#[repr(C)]
struct Input2 {
    kind: U32,
    size: U16,
    data: Report,
}

// struct uhid_output_req.
#[derive(FromBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C)]
struct Output {
    data: [u8; DATA_MAX],
    size: U16,
    rtype: u8,
}

// The common prefix of struct uhid_get_report_req and struct uhid_set_report_req.
#[derive(FromBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C)]
struct ReportRequest {
    id: U32,
    rnum: u8,
    rtype: u8,
}

// struct uhid_set_report_reply_req; for GET_REPORT_REPLY the kernel zero-fills size.
#[derive(IntoBytes, Immutable, Unaligned)]
#[repr(C)]
struct ReportReply {
    kind: U32,
    id: U32,
    err: U16,
}

// Layout checks against linux/uhid.h; each event starts with its u32 type.
const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(offset_of!(Create2, rd_data) == 4 + 276);
    assert!(EVENT_SIZE == offset_of!(Create2, rd_data) + DATA_MAX);
    assert!(size_of::<Input2>() == 4 + 2 + REPORT_SIZE);
    assert!(size_of::<Output>() == DATA_MAX + 3);
    assert!(size_of::<ReportRequest>() == 6);
    assert!(size_of::<ReportReply>() == 4 + 6);
};

pub fn create(id: &str) -> io::Result<File> {
    let mut device = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open("/dev/uhid")?;
    let event = Create2 {
        kind: CREATE2.into(),
        name: c_string(DEVICE_NAME)?,
        phys: [0; 64],
        uniq: c_string(id)?,
        rd_size: (FIDO_DESCRIPTOR.len() as u16).into(),
        bus: BUS_USB.into(),
        vendor: U32::ZERO,
        product: U32::ZERO,
        version: U32::ZERO,
        country: U32::ZERO,
        rd_data: FIDO_DESCRIPTOR,
    };
    write_event(&mut device, event.as_bytes())?;
    Ok(device)
}

pub fn input(device: &mut impl Write, report: &Report) -> io::Result<()> {
    let event = Input2 {
        kind: INPUT2.into(),
        size: (REPORT_SIZE as u16).into(),
        data: *report,
    };
    write_event(device, event.as_bytes())
}

pub fn output(device: &mut (impl Read + Write)) -> io::Result<OutputEvent> {
    let mut event = [0; EVENT_SIZE];
    let size = device.read(&mut event)?;
    let short = || io::Error::new(io::ErrorKind::UnexpectedEof, "short UHID event");
    let (kind, body) = U32::read_from_prefix(&event[..size]).map_err(|_| short())?;
    match kind.get() {
        OUTPUT => {
            let (output, _) = Output::ref_from_prefix(body).map_err(|_| short())?;
            let length = usize::from(output.size.get());
            let offset = match (output.rtype, length) {
                (OUTPUT_REPORT, REPORT_SIZE) => 0,
                // hidraw writes include report ID zero even for an unnumbered descriptor.
                (OUTPUT_REPORT, _) if length == REPORT_SIZE + 1 && output.data[0] == 0 => 1,
                (rtype, _) => return Ok(OutputEvent::Malformed { rtype, length }),
            };
            let (report, _) =
                Report::read_from_prefix(&output.data[offset..]).expect("DATA_MAX holds a report");
            Ok(OutputEvent::Report(report))
        }
        kind @ (GET_REPORT | SET_REPORT) => {
            let (request, _) = ReportRequest::ref_from_prefix(body).map_err(|_| short())?;
            let reply = ReportReply {
                kind: if kind == GET_REPORT {
                    GET_REPORT_REPLY
                } else {
                    SET_REPORT_REPLY
                }
                .into(),
                id: request.id,
                err: (rustix::io::Errno::OPNOTSUPP.raw_os_error() as u16).into(),
            };
            write_event(device, reply.as_bytes())?;
            Ok(OutputEvent::Ignored)
        }
        _ => Ok(OutputEvent::Ignored),
    }
}

// Copies text into a NUL-terminated fixed-size field.
fn c_string<const N: usize>(text: &str) -> io::Result<[u8; N]> {
    let mut field = [0; N];
    if text.len() >= N {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "UHID string too long",
        ));
    }
    field[..text.len()].copy_from_slice(text.as_bytes());
    Ok(field)
}

fn write_event(device: &mut impl Write, event: &[u8]) -> io::Result<()> {
    loop {
        match device.write(event) {
            Ok(size) if size == event.len() => return Ok(()),
            Ok(_) => return Err(io::Error::new(io::ErrorKind::WriteZero, "short UHID write")),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::{AsFd, BorrowedFd};
    use std::os::unix::net::{UnixDatagram, UnixStream};
    use std::sync::mpsc::{self, Sender};
    use std::thread;
    use std::time::Duration;

    struct TestDevice(UnixDatagram, Sender<()>);

    impl AsFd for TestDevice {
        fn as_fd(&self) -> BorrowedFd<'_> {
            self.0.as_fd()
        }
    }

    impl Read for TestDevice {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let size = self.0.recv(buf)?;
            self.1.send(()).unwrap();
            Ok(size)
        }
    }

    impl Write for TestDevice {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.send(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn output_event(length: u16) -> [u8; 4 + size_of::<Output>()] {
        let mut event = [0; 4 + size_of::<Output>()];
        event[..4].copy_from_slice(&OUTPUT.to_ne_bytes());
        event[4..4 + REPORT_SIZE].fill(0x5a);
        event[4 + DATA_MAX..4 + DATA_MAX + 2].copy_from_slice(&length.to_ne_bytes());
        event[4 + DATA_MAX + 2] = OUTPUT_REPORT;
        event
    }

    #[test]
    fn relay_drops_malformed_output_and_resumes_after_backpressure() {
        let (mut peer, mut client) = UnixStream::pair().unwrap();
        let (device, kernel) = UnixDatagram::pair().unwrap();
        let (read, observed) = mpsc::channel();
        let timeout = Duration::from_secs(2);
        client.set_read_timeout(Some(timeout)).unwrap();
        kernel.set_read_timeout(Some(timeout)).unwrap();
        peer.set_nonblocking(true).unwrap();
        let mut queued = 0;
        loop {
            match peer.write(&[0; REPORT_SIZE]) {
                Ok(n) if n != 0 => queued += n,
                Ok(_) => panic!("peer write made no progress"),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => panic!("{error}"),
            }
        }
        let worker = thread::spawn(move || crate::relay(&mut peer, TestDevice(device, read)));

        kernel.send(&output_event(REPORT_SIZE as u16 - 1)).unwrap();
        observed.recv_timeout(timeout).unwrap();
        kernel.send(&output_event(REPORT_SIZE as u16)).unwrap();
        observed.recv_timeout(timeout).unwrap();
        client.write_all(&[0x33; REPORT_SIZE]).unwrap();
        let mut input_event = [0; size_of::<Input2>()];
        assert_eq!(kernel.recv(&mut input_event).unwrap(), input_event.len());
        assert_eq!(&input_event[6..], &[0x33; REPORT_SIZE]);

        let mut received = vec![0; queued + REPORT_SIZE];
        client.read_exact(&mut received).unwrap();
        assert!(received[..queued].iter().all(|&byte| byte == 0));
        assert_eq!(&received[queued..], &[0x5a; REPORT_SIZE]);
        drop(client);
        worker.join().unwrap().unwrap();
    }
}
