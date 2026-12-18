//! Device leases: each broker connection holds a locked file in `LEASE_DIR`, named
//! by the random UHID `uniq` ID and recording the owner's UID. `owner_for_device`
//! maps a hidraw devpath back to that lease, which udev uses to set permissions.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

pub const LEASE_DIR: &str = "/run/lxfido/leases";
pub const DEVICE_NAME: &str = "lxfido FIDO";
const ID_PREFIX: &str = "lxfido-";
const UHID_PARENT: &str = "/devices/virtual/misc/uhid";
const QUOTA_PREFIX: &str = ".quota-";
pub const MAX_DEVICES_PER_UID: usize = 4;

pub struct Lease {
    path: PathBuf,
    id: String,
    lock_file: File,
    _quota_file: File,
}

impl Lease {
    pub fn create(directory: &Path, uid: u32) -> io::Result<Self> {
        let quota_file = quota_slot(directory, uid)?;
        let mut random = [0; 16];
        File::open("/dev/urandom")?.read_exact(&mut random)?;
        let id = random.iter().fold(String::from(ID_PREFIX), |mut id, byte| {
            use std::fmt::Write;
            write!(id, "{byte:02x}").expect("writing to a String cannot fail");
            id
        });
        let path = directory.join(&id);
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)?;
        let mut lease = Self {
            path,
            id,
            lock_file: file,
            _quota_file: quota_file,
        };
        lock(&lease.lock_file)?;
        writeln!(&mut lease.lock_file, "{uid}")?;
        Ok(lease)
    }

    pub fn id(&self) -> &str {
        &self.id
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.path) {
            eprintln!("lease_cleanup_failed id={} error={error}", self.id);
        }
    }
}

fn quota_slot(directory: &Path, uid: u32) -> io::Result<File> {
    for slot in 0..MAX_DEVICES_PER_UID {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .mode(0o600)
            .open(directory.join(format!("{QUOTA_PREFIX}{uid}-{slot}")))?;
        match lock(&file) {
            Ok(()) => return Ok(file),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => (),
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other(format!(
        "UID {uid} reached the lxfido limit of {MAX_DEVICES_PER_UID} active devices"
    )))
}

pub fn owner_for_device(devpath: &Path, leases: &Path) -> io::Result<Option<u32>> {
    owner_at(devpath, Path::new("/sys"), leases)
}

fn owner_at(devpath: &Path, sysfs: &Path, leases: &Path) -> io::Result<Option<u32>> {
    let Some(parent) = hid_parent(devpath) else {
        return Ok(None);
    };
    let properties = fs::read_to_string(sysfs.join(parent).join("uevent"))?;
    let Some(id) = device_id(&properties) else {
        return Ok(None);
    };
    let mut file = File::open(leases.join(id))?;
    // A killed worker may leave a file, but cannot leave its exclusive lock.
    match lock(&file) {
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => (),
        Err(error) => return Err(error),
        Ok(()) => return Err(io::Error::other(format!("inactive lease {id}"))),
    }
    let mut value = String::new();
    file.read_to_string(&mut value)?;
    parse_uid(&value)
        .map(Some)
        .ok_or_else(|| io::Error::other(format!("invalid UID in lease {id}")))
}

fn lock(file: &File) -> io::Result<()> {
    Ok(rustix::fs::flock(
        file,
        rustix::fs::FlockOperation::NonBlockingLockExclusive,
    )?)
}

fn hid_parent(devpath: &Path) -> Option<&Path> {
    let mut parts = devpath.strip_prefix(UHID_PARENT).ok()?.components();
    let Component::Normal(_) = parts.next()? else {
        return None;
    };
    if parts.next()? != Component::Normal("hidraw".as_ref()) {
        return None;
    }
    let Component::Normal(node) = parts.next()? else {
        return None;
    };
    if parts.next().is_some()
        || !node
            .to_str()?
            .strip_prefix("hidraw")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    devpath.parent()?.parent()?.strip_prefix("/").ok()
}

fn device_id(properties: &str) -> Option<&str> {
    let mut name = None;
    let mut id = None;
    for line in properties.lines() {
        if let Some(value) = line.strip_prefix("HID_NAME=") {
            name = Some(value);
        } else if let Some(value) = line.strip_prefix("HID_UNIQ=") {
            id = Some(value);
        }
    }
    if name != Some(DEVICE_NAME) {
        return None;
    }
    let id = id?;
    let token = id.strip_prefix(ID_PREFIX)?;
    (token.len() == 32
        && token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then_some(id)
}

fn parse_uid(value: &str) -> Option<u32> {
    let uid: u32 = value.strip_suffix('\n')?.parse().ok()?;
    (!matches!(uid, 0 | u32::MAX)).then_some(uid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ownership_lookup_is_limited_to_our_uhid_instance_ids() {
        let path = |s| hid_parent(Path::new(s)).is_some();
        assert!(path(
            "/devices/virtual/misc/uhid/0003:0000:0000.0001/hidraw/hidraw2"
        ));
        assert!(!path(
            "/devices/pci0000:00/0003:0000:0000.0001/hidraw/hidraw2"
        ));
        assert!(!path("/devices/virtual/misc/uhid/../hidraw/hidraw2"));

        let id = "lxfido-d34db33fd34db33fd34db33fd34db33f";
        assert_eq!(
            device_id(&format!("HID_NAME={DEVICE_NAME}\nHID_UNIQ={id}\n")),
            Some(id)
        );
        assert!(device_id(&format!(
            "HID_NAME={DEVICE_NAME}\nHID_UNIQ=lxfido-../other\n"
        ))
        .is_none());
        assert!(device_id(&format!("HID_NAME=Other device\nHID_UNIQ={id}\n")).is_none());
        assert_eq!(parse_uid("1002\n"), Some(1002));
        assert_eq!(parse_uid("4294967295\n"), None);
        assert_eq!(parse_uid("1002\n1003\n"), None);
    }

    #[test]
    fn ownership_tracks_live_instances_not_reused_node_numbers() {
        let mut template = std::env::temp_dir()
            .join("lxfido-test-XXXXXX")
            .into_os_string()
            .into_encoded_bytes();
        template.push(0);
        let result = unsafe { libc::mkdtemp(template.as_mut_ptr().cast()) };
        assert!(!result.is_null());
        use std::os::unix::ffi::OsStrExt;
        let dir = Path::new(std::ffi::OsStr::from_bytes(&template[..template.len() - 1]));
        let devpath = Path::new("/devices/virtual/misc/uhid/0003:0000:0000.0001/hidraw/hidraw1");
        let sys_parent = dir.join(hid_parent(devpath).unwrap());
        fs::create_dir_all(&sys_parent).unwrap();
        let uevent = sys_parent.join("uevent");

        let first = Lease::create(dir, 1002).unwrap();
        let second = Lease::create(dir, 1003).unwrap();
        fs::write(
            &uevent,
            format!("HID_NAME={DEVICE_NAME}\nHID_UNIQ={}\n", first.id()),
        )
        .unwrap();
        assert_eq!(owner_at(devpath, dir, dir).unwrap(), Some(1002));
        let stale_path = first.path.clone();
        drop(first);
        assert!(!stale_path.exists());
        fs::write(stale_path, "1002\n").unwrap();
        assert!(owner_at(devpath, dir, dir).is_err());
        fs::write(
            &uevent,
            format!("HID_NAME={DEVICE_NAME}\nHID_UNIQ={}\n", second.id()),
        )
        .unwrap();
        assert_eq!(owner_at(devpath, dir, dir).unwrap(), Some(1003));
        drop(second);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn active_device_quota_is_per_uid_and_released_with_the_lease() {
        let mut template = std::env::temp_dir()
            .join("lxfido-quota-test-XXXXXX")
            .into_os_string()
            .into_encoded_bytes();
        template.push(0);
        let result = unsafe { libc::mkdtemp(template.as_mut_ptr().cast()) };
        assert!(!result.is_null());
        use std::os::unix::ffi::OsStrExt;
        let dir = Path::new(std::ffi::OsStr::from_bytes(&template[..template.len() - 1]));

        let same_uid: Vec<_> = (0..MAX_DEVICES_PER_UID)
            .map(|_| Lease::create(dir, 1002).unwrap())
            .collect();
        assert!(Lease::create(dir, 1002).is_err());
        let other_uid = Lease::create(dir, 1003).unwrap();

        drop(same_uid);
        let replacement = Lease::create(dir, 1002).unwrap();
        drop((other_uid, replacement));
        fs::remove_dir_all(dir).unwrap();
    }
}
