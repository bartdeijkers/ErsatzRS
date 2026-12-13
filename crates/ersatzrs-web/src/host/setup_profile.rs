//! ADR 0149. Inspect before bootstrap creates the default folder. Never move an
//! open database. A confirmed change is checked again under the next host lock.
use super::state::AppState;
use ersatzrs_infra::{
    db::{DbPool, DEFAULT_SQLITE_FILE_NAME},
    file_system_layout, profile,
    startup_config::StartupConfig,
};
use ersatzrs_platform::single_instance::{Guard, LOCK_FILE_NAME};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Write},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};
use uuid::Uuid;

const ACTIVE: &str = "ersatzrs-profile.json";
const PENDING: &str = "ersatzrs-profile.pending.json";
static HOST: OnceLock<Host> = OnceLock::new();
static RESTART: AtomicBool = AtomicBool::new(false);
static ADOPTED: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
struct Host {
    bin: PathBuf,
    root: PathBuf,
    location: String,
    existing: bool,
    selection: Option<Selection>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) enum ProfileMode {
    Use,
    Create,
    Replace,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Selection {
    location: String,
    mode: ProfileMode,
    expected: Option<String>,
    language: String,
}

#[derive(Debug)]
pub(crate) struct ProfileLocation {
    pub path: String,
    pub current: bool,
    pub existing: bool,
    pub fixed: bool,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ProfileError {
    Invalid,
    Changed,
    Unavailable,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid or changed profile location",
    )
}

fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_symlink() => Err(invalid()),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn resolve(bin: &Path, location: &str) -> io::Result<PathBuf> {
    let path = Path::new(location);
    if location.trim().is_empty()
        || location.len() > 4096
        || location.chars().any(char::is_control)
        || location.contains(['?', '#', '%'])
        || location.starts_with("//")
        || location.starts_with(r"\\")
        || path.file_name().is_none()
        || path.components().any(|c| {
            matches!(c, Component::ParentDir)
                || matches!(c, Component::Normal(name) if name.to_string_lossy().contains(':'))
        })
        || (!path.is_absolute() && path.has_root())
    {
        return Err(invalid());
    }
    let root = bin.join(path);
    if !root.is_absolute() || root == bin || bin.starts_with(&root) {
        return Err(invalid());
    }
    for ancestor in root.ancestors() {
        if exists(ancestor)? && !ancestor.is_dir() {
            return Err(invalid());
        }
    }
    // A profile may contain credentials. Never serve it as a static asset.
    let options = super::config::leptos_configuration().leptos_options;
    let served = [
        Some(bin.join("site")),
        Some(bin.join("public")),
        super::assets::resolve_public_dir(&options),
        super::assets::resolve_pkg_dir(&options),
    ];
    for directory in served.into_iter().flatten() {
        let directory = std::path::absolute(directory)?;
        let public = directory.canonicalize().ok();
        if root.starts_with(&directory)
            || public.is_some_and(|public| {
                root.ancestors().any(|parent| {
                    parent
                        .canonicalize()
                        .is_ok_and(|actual| actual.starts_with(&public))
                })
            })
        {
            return Err(invalid());
        }
    }
    Ok(root)
}

fn read_selection(file: &Path) -> io::Result<Option<Selection>> {
    if !exists(file)? {
        return Ok(None);
    }
    let meta = fs::metadata(file)?;
    if !meta.is_file() || meta.len() > 16_384 {
        return Err(invalid());
    }
    serde_json::from_slice(&fs::read(file)?)
        .map(Some)
        .map_err(io::Error::other)
}

fn empty(root: &Path) -> io::Result<bool> {
    if !exists(root)? {
        return Ok(true);
    }
    for entry in fs::read_dir(root)? {
        if entry?.file_name() != LOCK_FILE_NAME {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Called by the single-threaded entry point before any profile files are opened.
/// Explicit deployment paths take precedence over a portable selection.
///
/// # Errors
/// A broken profile reference must not silently open a different database.
pub fn prepare(server: bool) -> io::Result<Option<PathBuf>> {
    let config = StartupConfig::load();
    if config.database_url.is_some() || file_system_layout::has_directory_override() {
        return Ok(None);
    }
    let bin = std::env::current_exe()?
        .parent()
        .ok_or_else(invalid)?
        .to_owned();
    let default = file_system_layout::app_state_folder();
    let selection = if server {
        read_selection(&bin.join(PENDING))?
    } else {
        None
    };
    let active = read_selection(&bin.join(ACTIVE))?;
    let location = selection
        .as_ref()
        .or(active.as_ref())
        .map_or_else(String::new, |s| s.location.clone());
    let root = if location.is_empty() {
        default
    } else {
        resolve(&bin, &location)?
    };
    // Look before Guard::acquire creates the folder and lock file.
    let existing = root.try_exists()?;
    if active.is_some() && selection.is_none() && !root.join(DEFAULT_SQLITE_FILE_NAME).is_file() {
        return Err(invalid());
    }
    let custom = (!location.is_empty()).then(|| root.clone());
    HOST.set(Host {
        bin,
        root,
        location,
        existing,
        selection,
    })
    .map_err(|_| invalid())?;
    Ok(custom)
}

pub(crate) fn pending(_state: &AppState) -> bool {
    RESTART.load(Ordering::Acquire)
}

impl Host {
    fn target(&self, location: &str) -> io::Result<PathBuf> {
        if location.is_empty() {
            return Ok(self.root.clone());
        }
        let root = resolve(&self.bin, location)?;
        if root != self.root && (root.starts_with(&self.root) || self.root.starts_with(&root)) {
            return Err(invalid());
        }
        Ok(root)
    }
}

async fn inspect_target(
    state: &AppState,
    location: &str,
) -> Result<(ProfileLocation, Option<String>), ProfileError> {
    let Some(host) = HOST.get() else {
        if !location.is_empty() {
            return Err(ProfileError::Invalid);
        }
        return Ok((
            ProfileLocation {
                path: String::new(),
                current: true,
                existing: true,
                fixed: true,
                revision: 0,
            },
            None,
        ));
    };
    let root = host.target(location).map_err(|_| ProfileError::Invalid)?;
    let current = root == host.root;
    let id = if current {
        (host.existing || ADOPTED.load(Ordering::Acquire)).then(|| state.device_uuid.to_string())
    } else if empty(&root).map_err(|_| ProfileError::Unavailable)? {
        None
    } else {
        let db = root.join(DEFAULT_SQLITE_FILE_NAME);
        if !exists(&db).map_err(|_| ProfileError::Invalid)? || !db.is_file() {
            return Err(ProfileError::Invalid);
        }
        Some(
            profile::identity(&root)
                .await
                .map_err(|_| ProfileError::Invalid)?
                .to_string(),
        )
    };
    let mut hash = DefaultHasher::new();
    (location, &root, &id, current, state.device_uuid).hash(&mut hash);
    Ok((
        ProfileLocation {
            path: root.display().to_string(),
            current,
            existing: id.is_some(),
            fixed: false,
            revision: hash.finish(),
        },
        id,
    ))
}

pub(crate) async fn inspect(
    state: &AppState,
    location: &str,
) -> Result<ProfileLocation, ProfileError> {
    inspect_target(state, location)
        .await
        .map(|(result, _)| result)
}

pub(crate) async fn select(
    state: &AppState,
    location: &str,
    revision: u64,
    mode: ProfileMode,
) -> Result<bool, ProfileError> {
    let (review, expected) = inspect_target(state, location).await?;
    if pending(state)
        || revision != review.revision
        || review.existing == (mode == ProfileMode::Create)
        || (review.fixed && mode != ProfileMode::Use)
    {
        return Err(ProfileError::Changed);
    }
    if review.current && mode != ProfileMode::Replace {
        ADOPTED.store(true, Ordering::Release);
        return Ok(false);
    }
    let host = HOST.get().ok_or(ProfileError::Invalid)?;
    if !review.current {
        // Check the target is writable and unclaimed before committing a
        // change. Startup must independently take the same lock again.
        let root = host.target(location).map_err(|_| ProfileError::Invalid)?;
        let _guard = Guard::acquire(&root).map_err(|_| ProfileError::Unavailable)?;
        // An existing lock can be acquired on a read-only volume. Check
        // directory writes independently before asking for a restart.
        tempfile::NamedTempFile::new_in(&root)
            .and_then(tempfile::NamedTempFile::close)
            .map_err(|_| ProfileError::Unavailable)?;
        if mode == ProfileMode::Create && !empty(&root).map_err(|_| ProfileError::Unavailable)? {
            return Err(ProfileError::Changed);
        }
    }
    let location = if review.current {
        host.location.clone()
    } else if StartupConfig::load().home_dir.is_some_and(|home| {
        Path::new(location) == home.join(ersatzrs_infra::db::DEFAULT_SQLITE_DIR_NAME)
    }) {
        String::new()
    } else {
        location.to_owned()
    };
    let selection = Selection {
        location,
        mode,
        expected,
        language: state
            .application
            .load_ui_settings()
            .await
            .map_err(|_| ProfileError::Unavailable)?
            .language,
    };
    stage(&host.bin, &selection).map_err(|_| ProfileError::Unavailable)?;
    RESTART.store(true, Ordering::Release);
    Ok(true)
}

// Never expose an incomplete instruction or overwrite a concurrent request.
fn stage(bin: &Path, selection: &Selection) -> io::Result<()> {
    let mut output = tempfile::NamedTempFile::new_in(bin)?;
    output.write_all(&serde_json::to_vec(selection)?)?;
    output.as_file().sync_all()?;
    output.persist_noclobber(bin.join(PENDING))?;
    Ok(())
}

/// Consume a switch only while exclusively owning the destination.
///
/// # Errors
/// Refuse busy or changed profiles before opening the production pool.
pub async fn activate(guard: Option<&Guard>) -> io::Result<()> {
    let Some(host) = HOST.get() else {
        return Ok(());
    };
    let Some(selection) = &host.selection else {
        return Ok(());
    };
    let guard = guard.ok_or_else(invalid)?;
    activate_selection(host, selection, guard).await
}

async fn activate_selection(host: &Host, selection: &Selection, _guard: &Guard) -> io::Result<()> {
    let root = &host.root;
    if read_selection(&host.bin.join(PENDING))?.as_ref() != Some(selection) {
        return Err(invalid());
    }
    let mut archived = None;
    match selection.mode {
        ProfileMode::Create if !empty(root)? => return Err(invalid()),
        ProfileMode::Create => {}
        ProfileMode::Use | ProfileMode::Replace => {
            if !exists(&root.join(DEFAULT_SQLITE_FILE_NAME))? || !exists(root)? {
                return Err(invalid());
            }
            let actual = profile::identity(root).await.map_err(io::Error::other)?;
            if selection.expected.as_deref() != Some(&actual.to_string()) {
                return Err(invalid());
            }
            if selection.mode == ProfileMode::Replace {
                archived = Some(archive(root, !selection.location.is_empty())?);
            }
        }
    }
    // Consume the one-shot instruction before migrations. An interrupted
    // startup must never archive a second time.
    if let Err(error) = fs::rename(host.bin.join(PENDING), host.bin.join(ACTIVE)) {
        if let Some((backup, moved)) = archived {
            restore(root, &backup, moved)?;
        }
        return Err(error);
    }
    Ok(())
}

fn restore(root: &Path, backup: &Path, moved: Vec<&str>) -> io::Result<()> {
    for name in moved.into_iter().rev() {
        if exists(&root.join(name))? {
            return Err(invalid());
        }
        fs::rename(backup.join(name), root.join(name))?;
    }
    Ok(())
}

fn archive(root: &Path, custom: bool) -> io::Result<(PathBuf, Vec<&'static str>)> {
    let mut entries = vec!["addons", "data"];
    if custom {
        entries.push("local");
    }
    entries.push(DEFAULT_SQLITE_FILE_NAME);
    for suffix in ["-wal", "-shm", "-journal"] {
        if exists(&root.join(format!("{DEFAULT_SQLITE_FILE_NAME}{suffix}")))? {
            return Err(io::Error::other("profile needs a clean SQLite shutdown"));
        }
    }
    let backup = root.join(format!("previous-{}", Uuid::new_v4()));
    fs::create_dir(&backup)?;
    let mut moved = Vec::new();
    for name in entries {
        let source = root.join(name);
        let result = exists(&source).and_then(|found| {
            if found {
                fs::rename(source, backup.join(name))?;
                moved.push(name);
            }
            Ok(())
        });
        if let Err(error) = result {
            restore(root, &backup, moved)?;
            return Err(error);
        }
    }
    Ok((backup, moved))
}

pub(super) async fn finish(pool: &DbPool) -> Result<(), sqlx::Error> {
    if let Some(selection) = HOST.get().and_then(|host| host.selection.as_ref()) {
        if selection.mode != ProfileMode::Use {
            profile::resume_new(pool, &selection.language).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
