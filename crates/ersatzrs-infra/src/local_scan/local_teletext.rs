//! Caller-owned local scan projection and optional, claim-fenced report writes.
//!
//! The leaf writer owns its transaction and must roll back every error. Source
//! acquisition is report-only: it neither selects captions nor observes pages.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::db::Db;
use crate::ffprobe::teletext_probe::TeletextProbeSnapshot;
use crate::ffprobe::{FfprobeExtractor, FfprobeMediaVersion, LocalTeletextAcquisition};
use crate::teletext_source::{self, SourceTeletextParents};
use ersatzrs_core::repositories::{ManagedLibraryOperationClaim, RepositoryError};
use ersatzrs_domain::MediaSourceKind;
use sqlx::Transaction;

use crate::local_scan::Result;

#[derive(Clone)]
pub struct LocalScanProbe {
    pub media: FfprobeMediaVersion,
    pub(super) teletext: LocalTeletextWrite,
}

impl From<FfprobeMediaVersion> for LocalScanProbe {
    fn from(media: FfprobeMediaVersion) -> Self {
        Self {
            media,
            teletext: LocalTeletextWrite {
                claim: None,
                acquisition: None,
                source_path: None,
                report_written: false,
            },
        }
    }
}

/// Retains the actual operation claim and original source handle until commit.
#[derive(Clone, Default)]
pub(crate) struct LocalTeletextWrite {
    claim: Option<ManagedLibraryOperationClaim>,
    acquisition: Option<Arc<LocalTeletextAcquisition>>,
    source_path: Option<PathBuf>,
    report_written: bool,
}

/// Acquire media and retain the original source for commit-time validation.
///
/// # Errors
/// Returns the probe error when acquisition fails.
pub async fn acquire(
    extractor: &FfprobeExtractor,
    path: &Path,
    claim: Option<&ManagedLibraryOperationClaim>,
) -> Result<LocalScanProbe> {
    let acquired = extractor.extract_local_with_teletext(path).await?;
    Ok(LocalScanProbe {
        media: acquired.media,
        teletext: LocalTeletextWrite {
            claim: claim.cloned(),
            acquisition: acquired.teletext,
            source_path: Some(path.to_owned()),
            report_written: false,
        },
    })
}

impl LocalTeletextWrite {
    /// Call before the first ordinary mutation and immediately before commit.
    /// After any report write a changed source requires whole-leaf rollback.
    pub(crate) async fn check_claim(
        &self,
        tx: &mut Transaction<'_, Db>,
        library_path_id: i64,
    ) -> Result<()> {
        if self.claim.is_none() {
            return Ok(());
        }
        super::local_scan_claim::check(tx, library_path_id, self.claim.as_ref()).await?;
        if self.report_written
            && !self
                .source_path
                .as_deref()
                .zip(self.acquisition.as_deref())
                .is_some_and(|(path, acquisition)| acquisition.is_current(path))
        {
            return Err(conflict("local source changed after teletext report write"));
        }
        Ok(())
    }

    /// Persist only after the ordinary writer has established fresh stream/file
    /// rows. No transaction, retry, commit or source probe is started here.
    pub(crate) async fn persist(
        &mut self,
        tx: &mut Transaction<'_, Db>,
        library_path_id: i64,
        version_id: i64,
        path: &Path,
    ) -> Result<()> {
        self.check_claim(tx, library_path_id).await?;
        let (Some(claim), Some(acquisition)) = (&self.claim, &self.acquisition) else {
            return Ok(());
        };
        if self.source_path.as_deref() != Some(path) {
            return Err(conflict("local teletext source association changed"));
        }
        if !acquisition.is_current(path) {
            return Ok(()); // No report writes yet; ordinary metadata may commit.
        }
        let TeletextProbeSnapshot::Available(streams) = acquisition.snapshot() else {
            return Ok(());
        };
        let context = parents_context(tx, library_path_id, version_id, path).await?;
        for stream in streams {
            let parents =
                fresh_parents(tx, version_id, context.file_id, stream.stream_index).await?;
            let observation = teletext_source::acquired_observation(
                context.source_id,
                MediaSourceKind::Local,
                parents,
                acquisition,
                stream,
            )?;
            if !acquisition.is_current(path) {
                if self.report_written {
                    return Err(conflict(
                        "local source changed during teletext report write",
                    ));
                }
                return Ok(());
            }
            if !teletext_source::replace(tx, claim, parents, &observation).await? {
                // Ordinary rows have already been changed by our caller. Stale
                // admission therefore requires rollback, never a successful skip.
                return Err(conflict(
                    "local scan claim changed during teletext report write",
                ));
            }
            self.report_written = true;
        }
        self.check_claim(tx, library_path_id).await
    }
}

struct ParentsContext {
    source_id: i64,
    file_id: i64,
}

async fn parents_context(
    tx: &mut Transaction<'_, Db>,
    library_path_id: i64,
    version_id: i64,
    path: &Path,
) -> Result<ParentsContext> {
    let sources: Vec<i64> = sqlx::query_scalar(
        r#"SELECT l."MediaSourceId" FROM "LibraryPath" p
           JOIN "Library" l ON l."Id"=p."LibraryId"
           JOIN "LocalLibrary" ll ON ll."Id"=l."Id"
           JOIN "LocalMediaSource" ls ON ls."Id"=l."MediaSourceId"
           WHERE p."Id"=? LIMIT 2"#,
    )
    .bind(library_path_id)
    .fetch_all(&mut **tx)
    .await?;
    let files: Vec<i64> = sqlx::query_scalar(
        r#"SELECT "Id" FROM "MediaFile" WHERE "MediaVersionId"=? AND "Path"=? LIMIT 2"#,
    )
    .bind(version_id)
    .bind(path.display().to_string())
    .fetch_all(&mut **tx)
    .await?;
    let ([source_id], [file_id]) = (sources.as_slice(), files.as_slice()) else {
        return Err(conflict(
            "local teletext requires exact current source and file parents",
        ));
    };
    Ok(ParentsContext {
        source_id: *source_id,
        file_id: *file_id,
    })
}

async fn fresh_parents(
    tx: &mut Transaction<'_, Db>,
    version_id: i64,
    file_id: i64,
    stream_index: i32,
) -> Result<SourceTeletextParents> {
    let streams: Vec<i64> = sqlx::query_scalar(
        r#"SELECT "Id" FROM "MediaStream" WHERE "MediaVersionId"=? AND "Index"=?
           AND "MediaStreamKind"=3 AND "Codec"='dvb_teletext' LIMIT 2"#,
    )
    .bind(version_id)
    .bind(stream_index)
    .fetch_all(&mut **tx)
    .await?;
    let [stream_id] = streams.as_slice() else {
        return Err(conflict(
            "local teletext requires one exact current subtitle stream",
        ));
    };
    Ok(SourceTeletextParents {
        media_version_id: version_id,
        media_stream_id: *stream_id,
        media_file_id: file_id,
    })
}

fn conflict(message: &'static str) -> crate::local_scan::ScannerError {
    RepositoryError::Conflict(message.to_owned()).into()
}

#[cfg(test)]
mod tests;
