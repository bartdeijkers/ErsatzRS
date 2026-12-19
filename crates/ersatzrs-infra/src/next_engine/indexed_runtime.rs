//! Bounded executable-bound contract probes for indexed readers and sessions.
use std::{
    fmt::Write as _,
    io::Read as _,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::{io::AsyncReadExt as _, process::Command};

const OUTPUT_LIMIT: usize = 128 * 1024;
const BINARY_LIMIT: u64 = 128 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);
const LAYOUT: &str = super::publication::indexed::INDEX_VERSION;

/// Redacted failures never include describe output, private paths or arguments.
#[derive(Debug, Clone, Copy, thiserror::Error, PartialEq, Eq)]
pub enum IndexedRuntimeError {
    #[error("Next does not advertise the required indexed playout contract")]
    Contract,
    #[error("Next indexed reader identity has changed")]
    Identity,
    #[error("Next indexed reader describe probe failed or exceeded its budget")]
    Probe,
}

/// Proof bound to one executable's bytes. Only a successful describe probe can
/// create a production permit; a version string is insufficient.
#[derive(Clone)]
pub struct IndexedReaderPermit {
    binary: PathBuf,
    digest: [u8; 32],
}

impl std::fmt::Debug for IndexedReaderPermit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IndexedReaderPermit { identity: verified }")
    }
}

#[derive(Deserialize)]
struct Description {
    describe_version: u32,
    contract: Contract,
}

#[derive(Deserialize)]
struct Contract {
    channel_config_schema: Schema,
    playout_schema: Schema,
    #[serde(default)]
    playout_layouts: Vec<String>,
    output_files: OutputFiles,
}

#[derive(Deserialize)]
struct OutputFiles {
    playlist: String,
    subtitle_playlist: String,
    ready: String,
    heartbeat: String,
    #[serde(default)]
    jukebox_observations_v1: Option<String>,
}

#[derive(Deserialize)]
struct Schema {
    uri: String,
    breaking: u32,
    compatible: u32,
}

impl Schema {
    fn supports(&self, kind: &str, breaking: u32, compatible: u32) -> bool {
        self.breaking == breaking
            && self.compatible >= compatible
            && self.uri
                == format!(
                    "https://ersatztv.org/{kind}/version/0.{}.{}",
                    self.breaking, self.compatible
                )
    }
}

fn description(output: &[u8]) -> Result<Description, IndexedRuntimeError> {
    if output.len() > OUTPUT_LIMIT {
        return Err(IndexedRuntimeError::Contract);
    }
    let description: Description =
        serde_json::from_slice(output).map_err(|_| IndexedRuntimeError::Contract)?;
    let files = &description.contract.output_files;
    if description.describe_version != 1
        || files.playlist != "live.m3u8"
        || files.subtitle_playlist != "live_sub.m3u8"
        || files.ready != ".ready"
        || files.heartbeat != ".heartbeat"
    {
        return Err(IndexedRuntimeError::Contract);
    }
    Ok(description)
}

fn validate(output: &[u8]) -> Result<(), IndexedRuntimeError> {
    let description = description(output)?;
    if !description
        .contract
        .channel_config_schema
        .supports("channel", 1, 4)
        || !description
            .contract
            .playout_schema
            .supports("playout", 0, 7)
        || !description
            .contract
            .playout_layouts
            .iter()
            .any(|layout| layout == LAYOUT)
    {
        return Err(IndexedRuntimeError::Contract);
    }
    Ok(())
}

fn validate_session(output: &[u8]) -> Result<(), IndexedRuntimeError> {
    // ADR0131's private 0.1.4 reader predates upstream SessionConfig. The
    // selected terminal upstream's 0.1.5 removes that ambiguity (ADR0135).
    let description = description(output)?;
    if !description
        .contract
        .channel_config_schema
        .supports("channel", 1, 5)
    {
        return Err(IndexedRuntimeError::Contract);
    }
    Ok(())
}

fn validate_indexed_session(output: &[u8]) -> Result<(), IndexedRuntimeError> {
    validate(output)?;
    if !description(output)?
        .contract
        .channel_config_schema
        .supports("channel", 1, 6)
    {
        return Err(IndexedRuntimeError::Contract);
    }
    Ok(())
}

pub(crate) async fn validate_worker_indexed_session(
    binary: &Path,
) -> Result<(), IndexedRuntimeError> {
    probe_contract(binary, TIMEOUT, None, validate_indexed_session)
        .await
        .map(|_| ())
}

/// Verify the private playback evidence contract before enabling a Next jukebox.
///
/// # Errors
/// Returns a redacted error for an unavailable executable or missing contract.
pub async fn validate_jukebox_worker() -> Result<(), IndexedRuntimeError> {
    let binary = super::host::channel_binary().map_err(|_| IndexedRuntimeError::Probe)?;
    probe_contract(&binary, TIMEOUT, None, |output| {
        let files = description(output)?.contract.output_files;
        if files.jukebox_observations_v1.as_deref() == Some(super::jukebox::FILE) {
            Ok(())
        } else {
            Err(IndexedRuntimeError::Contract)
        }
    })
    .await
    .map(|_| ())
}

pub(crate) async fn validate_worker_session(binary: &Path) -> Result<(), IndexedRuntimeError> {
    probe_contract(binary, TIMEOUT, None, validate_session)
        .await
        .map(|_| ())
}

async fn identity(binary: &Path) -> Result<[u8; 32], IndexedRuntimeError> {
    let binary = binary.to_owned();
    tokio::task::spawn_blocking(move || {
        // Reject nonregular paths before opening: a FIFO can otherwise wait
        // forever before the bounded hashing loop even starts.
        let before = std::fs::metadata(&binary).map_err(|_| IndexedRuntimeError::Identity)?;
        if !before.is_file() || before.len() == 0 || before.len() > BINARY_LIMIT {
            return Err(IndexedRuntimeError::Identity);
        }
        let mut file = std::fs::File::open(binary).map_err(|_| IndexedRuntimeError::Identity)?;
        let meta = file.metadata().map_err(|_| IndexedRuntimeError::Identity)?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > BINARY_LIMIT {
            return Err(IndexedRuntimeError::Identity);
        }
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 8192];
        let mut total = 0u64;
        loop {
            let length = file
                .read(&mut buffer)
                .map_err(|_| IndexedRuntimeError::Identity)?;
            if length == 0 {
                break;
            }
            total += length as u64;
            if total > BINARY_LIMIT {
                return Err(IndexedRuntimeError::Identity);
            }
            hasher.update(&buffer[..length]);
        }
        Ok(hasher.finalize().into())
    })
    .await
    .map_err(|_| IndexedRuntimeError::Identity)?
}

impl IndexedReaderPermit {
    pub(super) async fn qualify(
        binary: &Path,
        expected_sha256: Option<&str>,
    ) -> Result<Self, IndexedRuntimeError> {
        Self::probe(binary, TIMEOUT, expected_sha256).await
    }

    async fn probe(
        binary: &Path,
        timeout: Duration,
        expected_sha256: Option<&str>,
    ) -> Result<Self, IndexedRuntimeError> {
        let (binary, digest) = probe_contract(binary, timeout, expected_sha256, validate).await?;
        Ok(Self { binary, digest })
    }

    /// Recheck the requested executable before indexed session admission.
    /// # Errors
    /// Rejects a different path, changed bytes or an unavailable executable.
    pub async fn authorize(&self, binary: &Path) -> Result<(), IndexedRuntimeError> {
        let binary = tokio::fs::canonicalize(binary)
            .await
            .map_err(|_| IndexedRuntimeError::Identity)?;
        if binary != self.binary || identity(&binary).await? != self.digest {
            return Err(IndexedRuntimeError::Identity);
        }
        Ok(())
    }

    pub(super) async fn health(&self) -> Result<(), IndexedRuntimeError> {
        self.authorize(&self.binary).await
    }

    #[cfg(test)]
    pub(crate) fn fixture() -> Self {
        Self {
            binary: PathBuf::from("synthetic-indexed-reader"),
            digest: [0; 32],
        }
    }
}

async fn probe_contract(
    binary: &Path,
    timeout: Duration,
    expected_sha256: Option<&str>,
    validate: fn(&[u8]) -> Result<(), IndexedRuntimeError>,
) -> Result<(PathBuf, [u8; 32]), IndexedRuntimeError> {
    let (path, digest, output) = describe(binary, timeout, expected_sha256, None).await?;
    validate(&output)?;
    Ok((path, digest))
}

/// Use the same process, size and executable identity guards as session admission.
pub(crate) async fn describe_hardware(
    binary: &Path,
    config: &Path,
) -> Result<Vec<u8>, IndexedRuntimeError> {
    let (_, _, bytes) = describe(binary, Duration::from_secs(45), None, Some(config)).await?;
    validate_session(&bytes)?;
    Ok(bytes)
}

async fn describe(
    binary: &Path,
    timeout: Duration,
    expected_sha256: Option<&str>,
    probe_config: Option<&Path>,
) -> Result<(PathBuf, [u8; 32], Vec<u8>), IndexedRuntimeError> {
    let binary = tokio::fs::canonicalize(binary)
        .await
        .map_err(|_| IndexedRuntimeError::Identity)?;
    let binary = binary.as_path();
    let digest = identity(binary).await?;
    if let Some(expected) = expected_sha256 {
        let mut actual = String::with_capacity(64);
        for byte in digest {
            write!(&mut actual, "{byte:02x}").map_err(|_| IndexedRuntimeError::Identity)?;
        }
        if actual != expected {
            return Err(IndexedRuntimeError::Identity);
        }
    }
    let mut command = Command::new(binary);
    command.arg("describe");
    if let Some(path) = probe_config {
        command.arg("--probe").arg(path);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = crate::addons::spawn_managed_addon_process(command)
        .map_err(|_| IndexedRuntimeError::Probe)?;
    let stdout = child.stdout().take().ok_or(IndexedRuntimeError::Probe)?;
    let mut output = Vec::new();
    let result = tokio::time::timeout(timeout, async {
        stdout
            .take(OUTPUT_LIMIT as u64 + 1)
            .read_to_end(&mut output)
            .await
            .map_err(|_| IndexedRuntimeError::Probe)?;
        if output.len() > OUTPUT_LIMIT {
            return Err(IndexedRuntimeError::Probe);
        }
        let status = child.wait().await.map_err(|_| IndexedRuntimeError::Probe)?;
        if !status.success() {
            return Err(IndexedRuntimeError::Probe);
        }
        Ok(())
    })
    .await;
    match result {
        Ok(Ok(())) => {}
        other => {
            let _ = tokio::time::timeout(TIMEOUT, child.kill()).await;
            return Err(other
                .ok()
                .and_then(Result::err)
                .unwrap_or(IndexedRuntimeError::Probe));
        }
    }
    if identity(binary).await? != digest {
        return Err(IndexedRuntimeError::Identity);
    }
    Ok((binary.to_owned(), digest, output))
}

#[cfg(test)]
#[path = "indexed_runtime_tests.rs"]
pub(in crate::next_engine) mod tests;
