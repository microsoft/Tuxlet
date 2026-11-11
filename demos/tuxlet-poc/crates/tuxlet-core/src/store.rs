use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use fs2::FileExt;
use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

/// Local state sections are short, so concurrent commands queue for them instead of failing.
const STATE_WAIT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(100);

pub struct Store {
    pub root: PathBuf,
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn read<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let path = self.root.join(name);
        match fs::read(&path) {
            Ok(bytes) => {
                Ok(Some(serde_json::from_slice(&bytes).with_context(|| {
                    format!("Invalid state {}", path.display())
                })?))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Guards short read-modify-write sections of shared local files. Never hold it across slow
    /// Azure or network work; use [`Store::lock_resource`] for that.
    pub fn lock(&self) -> Result<File> {
        self.lock_within(STATE_WAIT)
    }

    fn lock_within(&self, wait: Duration) -> Result<File> {
        private_dir(&self.root)?;
        acquire(&self.root.join(".lock"), wait)?.context(
            "Another Tuxlet command held local state for too long; retry when it finishes.",
        )
    }

    /// Serializes slow work on one resource (a VM, resource group, or operation) without blocking
    /// commands for other resources. Keys are case-insensitive. Returns `None` if another process
    /// still holds the lock after `wait`; the lock is released when the file is dropped or the
    /// process exits.
    pub fn lock_resource(&self, key: &str, wait: Duration) -> Result<Option<File>> {
        let dir = self.root.join("locks");
        private_dir(&dir)?;
        let name = Uuid::new_v5(&Uuid::NAMESPACE_URL, key.to_lowercase().as_bytes());
        acquire(&dir.join(format!("{name}.lock")), wait)
    }

    pub fn write<T: Serialize>(&self, name: &str, value: &T) -> Result<()> {
        atomic_write(&self.root.join(name), &serde_json::to_vec_pretty(value)?)
    }
}

fn acquire(path: &Path, wait: Duration) -> Result<Option<File>> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let deadline = Instant::now() + wait;
    let contended = fs2::lock_contended_error().raw_os_error();
    loop {
        match file.try_lock_exclusive() {
            Ok(()) => return Ok(Some(file)),
            Err(error) if error.raw_os_error() == contended => {}
            Err(error) => return Err(error.into()),
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(POLL);
    }
}

pub fn private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("State file needs a parent directory")?;
    private_dir(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn state_is_persistent_exclusive_and_corruption_is_not_reset() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().into());
        let lock = store.lock().unwrap();
        assert!(store.lock_within(Duration::from_millis(50)).is_err());
        store.write("state.json", &vec!["one"]).unwrap();
        store.write("state.json", &vec!["two"]).unwrap();
        assert_eq!(
            store.read::<Vec<String>>("state.json").unwrap().unwrap(),
            ["two"]
        );
        fs::write(temp.path().join("state.json"), "broken").unwrap();
        assert!(store.read::<Vec<String>>("state.json").is_err());
        drop(lock);
        assert!(store.lock().is_ok());
    }

    #[test]
    fn state_lock_waits_for_a_short_holder_instead_of_failing() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().into());
        let lock = store.lock().unwrap();
        let release = thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            drop(lock);
        });
        assert!(store.lock_within(Duration::from_secs(10)).is_ok());
        release.join().unwrap();
    }

    #[test]
    fn resource_locks_only_block_the_same_resource() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().into());
        let _state = store.lock().unwrap();
        let vm = store.lock_resource("vm:/A", Duration::ZERO).unwrap();
        assert!(vm.is_some(), "global state lock must not block resources");
        assert!(
            store
                .lock_resource("vm:/b", Duration::ZERO)
                .unwrap()
                .is_some()
        );
        assert!(
            store
                .lock_resource("VM:/a", Duration::from_millis(50))
                .unwrap()
                .is_none()
        );
        drop(vm);
        assert!(
            store
                .lock_resource("vm:/a", Duration::ZERO)
                .unwrap()
                .is_some()
        );
    }
}
