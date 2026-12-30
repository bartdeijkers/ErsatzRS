//! Event-counted rotation. The lock belongs to the log directory, since two
//! server state directories can share the same application data directory.
use super::{LogRotation, DEFAULT_LOG_FILE_NAME};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const COUNTER: &str = ".ErsatzRS.rotation";

/// File output for the server's tracing subscriber.
pub struct RotatingLog {
    directory: PathBuf,
    state: Mutex<State>,
}

struct State {
    limits: Option<LogRotation>,
    cleanup_pending: bool,
}

impl RotatingLog {
    /// Start writing in the given log directory, retrying unavailable storage
    /// on the next event. If the settings query failed, pass `None` to defer
    /// deleting any files until a successful reload.
    #[must_use]
    pub fn new(directory: PathBuf, limits: Option<LogRotation>) -> Self {
        let log = Self {
            directory,
            state: Mutex::new(State {
                limits,
                cleanup_pending: true,
            }),
        };
        if let Some(limits) = limits {
            log.reload(limits);
        }
        log
    }

    /// Apply retention immediately. A reduced event limit rolls the active
    /// file on the next event, just like a normally filled file.
    pub fn reload(&self, limits: LogRotation) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.limits = Some(limits);
        state.cleanup_pending = true;
        if let Ok(_lock) = self.lock_directory() {
            if open_log_readonly(&self.directory.join(DEFAULT_LOG_FILE_NAME))
                .and_then(|file| file.metadata())
                .is_ok_and(|m| m.len() > 0)
            {
                let _ = self.prune(limits);
                state.cleanup_pending = false;
            }
        }
    }

    /// Append one formatted event, regardless of its number of lines.
    ///
    /// # Errors
    /// Returns storage errors to the caller without logging them recursively.
    pub fn append_event(&self, event: &[u8]) -> io::Result<()> {
        if event.is_empty() {
            return Ok(());
        }
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut counter = self.lock_directory()?;
        let path = self.directory.join(DEFAULT_LOG_FILE_NAME);
        let (mut active, mut bytes) =
            open_regular(&path, OpenOptions::new().create(true).append(true))?;
        let limit = state.limits.unwrap_or_default().events_per_file;
        let mut count = event_count(&mut counter, &path, bytes, limit)?;
        if count >= limit {
            drop(active);
            self.archive(&path)?;
            state.cleanup_pending = true;
            (active, bytes) =
                open_regular(&path, OpenOptions::new().create_new(true).append(true))?;
            count = 0;
        }
        active.write_all(event)?;
        counter.rewind()?;
        let mut record = [0; 12];
        record[..8].copy_from_slice(&(bytes + event.len() as u64).to_le_bytes());
        record[8..].copy_from_slice(&(count + 1).to_le_bytes());
        counter.write_all(&record)?;
        // Never delete the previous file until the new event has been written.
        if let Some(limits) = state.limits.filter(|_| state.cleanup_pending) {
            let _ = self.prune(limits);
            state.cleanup_pending = false;
        }
        Ok(())
    }

    // The returned handle owns the exclusive lock until dropped. Never rename
    // or remove this file: doing so would split the lock between two inodes.
    fn lock_directory(&self) -> io::Result<File> {
        match fs::symlink_metadata(&self.directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::create_dir_all(&self.directory)?;
            }
            Err(error) => return Err(error),
            Ok(metadata) if !metadata.is_dir() => {
                return Err(io::Error::other("expected a log directory"))
            }
            Ok(_) => {}
        }
        let (lock, _) = open_regular(
            &self.directory.join(COUNTER),
            OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(false),
        )?;
        lock.lock()?;
        Ok(lock)
    }

    fn archive(&self, active: &Path) -> io::Result<()> {
        let mut last = 0;
        for entry in fs::read_dir(&self.directory)? {
            let name = entry?.file_name().to_ascii_lowercase();
            if let Some(generation) = generation(Path::new(&name), "ersatzrs.") {
                // Reserve directories, links and case variants on every platform.
                last = last.max(generation);
            }
        }
        let next = last
            .checked_add(1)
            .ok_or_else(|| io::Error::other("log generation exhausted"))?;
        let dest = self.directory.join(format!("ErsatzRS.{next:020}.log"));
        fs::rename(active, dest)
    }

    fn prune(&self, limits: LogRotation) -> io::Result<()> {
        let mut archives = Vec::new();
        for entry in fs::read_dir(&self.directory)? {
            let path = entry?.path();
            if is_log_archive(&path) && open_log_readonly(&path).is_ok() {
                archives.push(path);
            }
        }
        archives.sort_unstable();
        let excess = archives
            .len()
            .saturating_sub((limits.retained_files - 1) as usize);
        for path in archives.into_iter().take(excess) {
            // A busy archive must not block removal of other old files.
            // Retry on rotation or reload, not on every subsequent event.
            let _ = fs::remove_file(path);
        }
        Ok(())
    }
}

/// Whether the basename matches a generated archive, independent of file type.
#[must_use]
pub fn is_log_archive(path: &Path) -> bool {
    generation(path, "ErsatzRS.").is_some()
}

fn generation(path: &Path, prefix: &str) -> Option<u64> {
    let digits = path
        .file_name()?
        .to_str()?
        .strip_prefix(prefix)?
        .strip_suffix(".log")?;
    if digits.len() != 20 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|&n| n != 0)
}

// Save the byte length alongside the count so ordinary restarts (including
// multiline events) and other writers need no scan. A legacy log or external
// change has no trustworthy boundaries: conservatively count physical lines,
// stopping at the limit without allocating for arbitrary line lengths.
fn event_count(counter: &mut File, active: &Path, bytes: u64, limit: u32) -> io::Result<u32> {
    if bytes == 0 {
        return Ok(0);
    }
    let mut length = [0; 8];
    let mut count = [0; 4];
    if counter.read_exact(&mut length).is_ok()
        && u64::from_le_bytes(length) == bytes
        && counter.read_exact(&mut count).is_ok()
    {
        return Ok(u32::from_le_bytes(count));
    }
    let file = match open_log_readonly(active) {
        Ok(file) => file,
        // A legacy append-only log has no recoverable count.
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut reader = BufReader::new(file);
    let mut events = 0;
    while events < limit && reader.skip_until(b'\n')? != 0 {
        events += 1;
    }
    Ok(events)
}

/// Open an existing log file without following a link in its final component.
///
/// # Errors
/// Returns an error for inaccessible paths, links and non-regular files.
pub fn open_log_readonly(path: &Path) -> io::Result<File> {
    open_regular(path, OpenOptions::new().read(true)).map(|(file, _)| file)
}

fn open_regular(path: &Path, options: &mut OpenOptions) -> io::Result<(File, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !regular(&metadata) {
        return Err(io::Error::other("expected a regular log file"));
    }
    // The Windows std metadata link count is still unstable. Inspect the
    // opened handle, including for archives and the writable counter.
    #[cfg(windows)]
    if winapi_util::file::information(&file)?.number_of_links() != 1 {
        return Err(io::Error::other("expected a log file without hard links"));
    }
    Ok((file, metadata.len()))
}

fn regular(metadata: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        metadata.is_file() && metadata.nlink() == 1
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.is_file() && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    }
}

#[cfg(test)]
mod tests;
