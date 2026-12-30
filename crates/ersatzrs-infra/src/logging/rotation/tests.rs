use super::*;
use std::sync::Arc;

fn limits(events_per_file: u32, retained_files: u32) -> LogRotation {
    LogRotation {
        events_per_file,
        retained_files,
    }
}

fn archives(dir: &Path) -> Vec<PathBuf> {
    let mut files = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| is_log_archive(path))
        .collect::<Vec<_>>();
    files.sort();
    files
}

#[test]
fn tracing_writes_one_buffer_per_event_and_restart_keeps_multiline_counts() {
    struct Sink(Arc<RotatingLog>);
    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.append_event(buf)?;
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let writer = Arc::new(RotatingLog::new(dir.path().to_owned(), Some(limits(2, 3))));
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || Sink(Arc::clone(&writer)))
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        tracing::info!("first\ncontinued\nlast");
    });

    let log = RotatingLog::new(dir.path().to_owned(), Some(limits(2, 3)));
    log.append_event(b"second\n").unwrap();
    assert!(archives(dir.path()).is_empty());
    log.append_event(b"third\n").unwrap();
    let archive = fs::read_to_string(&archives(dir.path())[0]).unwrap();
    assert!(archive.contains("first\ncontinued\nlast"));
    assert!(archive.ends_with("second\n"));
    assert_eq!(
        fs::read(dir.path().join(DEFAULT_LOG_FILE_NAME)).unwrap(),
        b"third\n"
    );
}

#[test]
fn restart_and_live_retention_include_active_and_keep_unrelated_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let active = path.join(DEFAULT_LOG_FILE_NAME);
    fs::write(&active, b"legacy\n").unwrap();
    let others = [
        "other.log",
        "ErsatzRS.00001.log",
        "ersatzrs.00000000000000000001.log",
    ];
    for name in others {
        fs::write(path.join(name), b"unrelated").unwrap();
    }
    let log = RotatingLog::new(path.to_owned(), Some(limits(1, 3)));
    for event in [b"a\n", b"b\n", b"c\n"] {
        log.append_event(event).unwrap();
    }
    let files = archives(path);
    assert_eq!(files.len(), 2);
    assert_eq!(fs::read(&files[0]).unwrap(), b"a\n");
    assert_eq!(fs::read(&files[1]).unwrap(), b"b\n");

    log.reload(limits(2, 1));
    assert!(archives(path).is_empty());
    log.append_event(b"d\n").unwrap();
    assert_eq!(fs::read(&active).unwrap(), b"c\nd\n");
    log.append_event(b"e\n").unwrap();
    assert_eq!(fs::read(&active).unwrap(), b"e\n");
    assert!(archives(path).is_empty());
    for name in others {
        assert_eq!(fs::read(path.join(name)).unwrap(), b"unrelated");
    }
}

#[test]
fn independent_writers_share_the_event_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    std::thread::scope(|scope| {
        for worker in 0..4 {
            scope.spawn(move || {
                let log = RotatingLog::new(path.to_owned(), Some(limits(10, 10)));
                for event in 0..25 {
                    log.append_event(format!("{}\n", worker * 25 + event).as_bytes())
                        .unwrap();
                }
            });
        }
    });
    let mut files = archives(path);
    files.push(path.join(DEFAULT_LOG_FILE_NAME));
    assert_eq!(files.len(), 10);
    let mut numbers = Vec::new();
    for file in files {
        let text = fs::read_to_string(file).unwrap();
        assert_eq!(text.lines().count(), 10);
        numbers.extend(text.lines().map(|line| line.parse::<i32>().unwrap()));
    }
    numbers.sort_unstable();
    assert_eq!(numbers, (0..100).collect::<Vec<_>>());
}

#[test]
fn unavailable_active_file_preserves_history_and_retries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let archive = path.join("ErsatzRS.00000000000000000001.log");
    let active = path.join(DEFAULT_LOG_FILE_NAME);
    fs::create_dir(&active).unwrap();
    fs::write(&archive, b"old\n").unwrap();
    let log = RotatingLog::new(path.to_owned(), Some(limits(1, 1)));
    assert!(log.append_event(b"failed\n").is_err());
    assert_eq!(fs::read(&archive).unwrap(), b"old\n");
    fs::remove_dir(&active).unwrap();
    log.append_event(b"next\n").unwrap();
    assert_eq!(fs::read(&active).unwrap(), b"next\n");
    assert!(!archive.exists());
}

#[test]
fn unavailable_settings_defer_cleanup_until_reload() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let retained = super::super::DEFAULT_LOG_RETAINED_FILES;
    for generation in 1..=retained {
        fs::write(
            path.join(format!("ErsatzRS.{generation:020}.log")),
            b"old\n",
        )
        .unwrap();
    }
    fs::write(path.join(DEFAULT_LOG_FILE_NAME), b"legacy\n").unwrap();
    let log = RotatingLog::new(path.to_owned(), None);
    log.append_event(b"next\n").unwrap();
    assert_eq!(archives(path).len(), retained as usize);
    log.reload(limits(2, 2));
    assert_eq!(archives(path).len(), 1);
}

#[test]
fn hard_links_cannot_be_read_written_or_pruned() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let target = path.join("unrelated");
    let active = path.join(DEFAULT_LOG_FILE_NAME);
    let counter = path.join(COUNTER);
    let archive = path.join("ErsatzRS.00000000000000000001.log");
    fs::write(&target, b"original").unwrap();
    fs::hard_link(&target, &counter).unwrap();
    let log = RotatingLog::new(path.to_owned(), Some(limits(1, 1)));
    assert!(log.append_event(b"ignored\n").is_err());
    fs::remove_file(counter).unwrap();
    fs::hard_link(&target, &active).unwrap();
    assert!(open_log_readonly(&active).is_err());
    assert!(log.append_event(b"ignored\n").is_err());
    fs::remove_file(active).unwrap();
    fs::hard_link(&target, &archive).unwrap();
    log.append_event(b"ok\n").unwrap();
    assert_eq!(fs::read(archive).unwrap(), b"original");
}

// Creating symlinks requires elevated privileges on some Windows hosts.
#[cfg(unix)]
#[test]
fn links_are_never_followed_or_pruned() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let target = path.join("unrelated");
    let active = path.join(DEFAULT_LOG_FILE_NAME);
    let link = path.join("ErsatzRS.00000000000000000001.log");
    fs::write(&target, b"original").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let log = RotatingLog::new(path.to_owned(), Some(limits(1, 1)));
    std::os::unix::fs::symlink(&target, &active).unwrap();
    assert!(open_log_readonly(&active).is_err());
    assert!(log.append_event(b"ignored\n").is_err());
    fs::remove_file(&active).unwrap();
    log.append_event(b"ok\n").unwrap();
    assert!(link.is_symlink());
    assert_eq!(fs::read(target).unwrap(), b"original");
}
