//! Named Azure scopes and the user's explicit local selection.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::{fs, io};
use tempfile::NamedTempFile;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error(
        "No Tuxlet configuration at {0}. Run `tux configure --context NAME --tenant ID --subscription ID`."
    )]
    Missing(PathBuf),
    #[error("Could not read Tuxlet configuration at {0}: {1}")]
    Read(PathBuf, #[source] io::Error),
    #[error("Invalid Tuxlet configuration at {0}: {1}")]
    Invalid(PathBuf, #[source] serde_json::Error),
    #[error("Could not save Tuxlet configuration at {0}: {1}")]
    Write(PathBuf, #[source] io::Error),
    #[error("Another command is updating {0}. Retry when it finishes.")]
    Busy(PathBuf),
    #[error(
        "Context names must be nonempty, without whitespace, control characters or a leading '-'."
    )]
    InvalidName,
    #[error("Ambiguous context '{0}': remove duplicate names from the configuration.")]
    Duplicate(String),
    #[error(
        "No contexts configured. Run `tux configure --context NAME --tenant ID --subscription ID`."
    )]
    Empty,
    #[error(
        "No context selected ({0} configured). Pass --context NAME or run `tux context use NAME` with the same --config path if supplied."
    )]
    NotSelected(usize),
    #[error("Unknown context '{0}'. Run `tux context list` to see configured contexts.")]
    Unknown(String),
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Context {
    pub name: String,
    pub tenant_id: Uuid,
    pub subscription_id: Uuid,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    pub current_context: Option<String>,
    pub contexts: Vec<Context>,
}

pub fn validate_name(name: &str) -> Result<(), ConfigError> {
    if name.is_empty()
        || name.starts_with('-')
        || name.contains(char::is_whitespace)
        || name.contains(char::is_control)
    {
        return Err(ConfigError::InvalidName);
    }
    Ok(())
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let bytes = fs::read(path).map_err(|err| match err.kind() {
            io::ErrorKind::NotFound => ConfigError::Missing(path.into()),
            _ => ConfigError::Read(path.into(), err),
        })?;
        let config: Self =
            serde_json::from_slice(&bytes).map_err(|err| ConfigError::Invalid(path.into(), err))?;
        let mut names = HashSet::new();
        for context in &config.contexts {
            validate_name(&context.name)?;
            if !names.insert(&context.name) {
                return Err(ConfigError::Duplicate(context.name.clone()));
            }
        }
        if config.contexts.is_empty() {
            return Err(ConfigError::Empty);
        }
        Ok(config)
    }

    pub fn select(&self, name: Option<&str>) -> Result<&Context, ConfigError> {
        let name = name
            .or(self.current_context.as_deref())
            .ok_or(ConfigError::NotSelected(self.contexts.len()))?;
        self.contexts
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| ConfigError::Unknown(name.into()))
    }

    pub fn configure(path: &Path, context: Context) -> Result<(), ConfigError> {
        validate_name(&context.name)?;
        let _lock = Self::lock_for_update(path)?;
        let mut config = match Self::load(path) {
            Ok(config) => config,
            Err(ConfigError::Missing(_) | ConfigError::Empty) => Self::default(),
            Err(err) => return Err(err),
        };
        let existing = config.contexts.iter_mut().find(|c| c.name == context.name);
        // Rebinding a name must not silently retarget a saved selection.
        if config.current_context.as_ref() == Some(&context.name)
            && existing.as_deref() != Some(&context)
        {
            config.current_context = None;
        }
        if let Some(old) = existing {
            *old = context;
        } else {
            config.contexts.push(context);
        }
        config.save(path)
    }

    pub fn use_context(path: &Path, name: String) -> Result<Context, ConfigError> {
        let _lock = Self::lock_for_update(path)?;
        let mut config = Self::load(path)?;
        let selected = config.select(Some(&name))?.clone();
        config.current_context = Some(name);
        config.save(path)?;
        Ok(selected)
    }

    // The config itself is replaced on save. Keep a stable sibling file so
    // every writer locks the same file from before load until after persist.
    fn lock_for_update(path: &Path) -> Result<fs::File, ConfigError> {
        let open = || -> io::Result<fs::File> {
            let parent = path.parent().unwrap_or(Path::new("."));
            let mut dirs = fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut dirs, 0o700);
            dirs.recursive(true).create(parent)?;
            fs::File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(path.with_added_extension("lock"))
        };
        let lock = open().map_err(|err| ConfigError::Write(path.into(), err))?;
        lock.try_lock().map_err(|err| match err {
            fs::TryLockError::WouldBlock => ConfigError::Busy(path.into()),
            fs::TryLockError::Error(err) => ConfigError::Write(path.into(), err),
        })?;
        Ok(lock)
    }

    fn save(&self, path: &Path) -> Result<(), ConfigError> {
        let write = || -> io::Result<()> {
            let parent = path.parent().unwrap_or(Path::new("."));
            let mut file = NamedTempFile::new_in(parent)?;
            serde_json::to_writer_pretty(&mut file, self)?;
            file.persist(path)?;
            Ok(())
        };
        write().map_err(|err| ConfigError::Write(path.into(), err))
    }
}
