//! Correlate bytes consumed from the public HLS route with the segments
//! written by the `FFmpeg` process for one requested programme.
use super::{parse_extinf_duration, parsed_playlist_segments};
use crate::{db::DbPool, repositories::SqliteJukeboxRepository};
use async_trait::async_trait;
use ersatzrs_core::{hls::HlsJukeboxReceipt, repositories::jukebox::JukeboxRepository};
use ersatzrs_domain::jukebox::PlaybackObservation;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::io::AsyncReadExt;

pub(super) async fn record_terminal_failure(pool: &DbPool, item: i64) {
    if let Err(error) = SqliteJukeboxRepository(pool.clone())
        .observe(
            item,
            PlaybackObservation::PlaybackFailed,
            ersatzrs_time::Utc::now(),
        )
        .await
    {
        tracing::warn!(item_id=item, %error, "could not record terminal HLS jukebox failure");
    }
}

type Digests = HashMap<String, [u8; 32]>;

#[derive(Clone, Copy)]
pub(super) struct Claim<'a> {
    pub pool: &'a DbPool,
    pub item: i64,
    pub duration: Duration,
    pub terminal: bool,
    pub output_rate: Option<super::FrameRate>,
}

#[derive(Default)]
pub(super) struct SegmentClaims {
    active: Option<(HashSet<String>, Arc<Attempt>)>,
    completed: HashMap<String, Arc<Attempt>>,
}

impl SegmentClaims {
    pub(super) fn begin(
        &mut self,
        dir: &Path,
        baseline: Option<&HashSet<String>>,
        claim: Option<Claim<'_>>,
    ) -> Option<Arc<Attempt>> {
        self.active = None;
        let Some(baseline) = baseline else {
            self.completed.clear();
            return None;
        };
        self.completed.retain(|name, _| baseline.contains(name));
        let Claim {
            pool,
            item,
            duration,
            terminal,
            output_rate,
        } = claim?;
        tracing::debug!(
            item,
            terminal,
            duration_ms = duration.as_millis(),
            "tracking linked HLS producer"
        );
        let attempt = Arc::new(Attempt {
            ledger: SqliteJukeboxRepository(pool.clone()),
            item,
            dir: dir.to_owned(),
            output_rate,
            duration,
            terminal,
            receipts: tokio::sync::Mutex::new(Receipts {
                running: true,
                ..Default::default()
            }),
        });
        self.active = Some((baseline.clone(), attempt.clone()));
        Some(attempt)
    }

    pub(super) fn receipt(&self, name: &str) -> Option<Arc<dyn HlsJukeboxReceipt>> {
        let attempt = self.attempt(name)?;
        Some(Arc::new(SegmentReceipt {
            attempt,
            name: name.to_owned(),
        }))
    }
    pub(super) fn attempt(&self, name: &str) -> Option<Arc<Attempt>> {
        if !is_media_segment(name) {
            return None;
        }
        self.completed
            .get(name)
            .or_else(|| {
                let (baseline, active) = self.active.as_ref()?;
                (!baseline.contains(name)).then_some(active)
            })
            .cloned()
    }
}

fn is_media_segment(name: &str) -> bool {
    let path = Path::new(name);
    let mut components = path.components();
    matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
        && matches!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("ts" | "m4s")
        )
}

pub(super) struct Attempt {
    ledger: SqliteJukeboxRepository,
    item: i64,
    dir: PathBuf,
    output_rate: Option<super::FrameRate>,
    duration: Duration,
    terminal: bool,
    receipts: tokio::sync::Mutex<Receipts>,
}

#[derive(Default)]
struct Receipts {
    running: bool,
    observed: Digests,
    published_durations: HashMap<String, Duration>,
    normalized: HashMap<String, ([u8; 32], [u8; 32])>,
    expected: Option<Digests>,
    started: bool,
    completed: bool,
}

impl Receipts {
    fn matches(&self, name: &str, a: &[u8; 32], b: &[u8; 32]) -> bool {
        a == b
            || self.normalized.get(name).is_some_and(|(before, after)| {
                (a == before && b == after) || (a == after && b == before)
            })
    }

    fn observation(&self, terminal: bool) -> Option<PlaybackObservation> {
        let Some(expected) = self.expected.as_ref() else {
            return (self.running && !self.started && !self.observed.is_empty())
                .then_some(PlaybackObservation::Started);
        };
        if expected.is_empty() || self.completed {
            return None;
        }
        let mut matched = expected.iter().map(|(name, digest)| {
            self.observed
                .get(name)
                .is_some_and(|seen| self.matches(name, seen, digest))
        });
        if terminal && matched.clone().all(|matched| matched) {
            Some(PlaybackObservation::Completed)
        } else if !self.started && matched.any(|matched| matched) {
            Some(PlaybackObservation::Started)
        } else {
            None
        }
    }
}

struct SegmentReceipt {
    attempt: Arc<Attempt>,
    name: String,
}

#[async_trait]
impl HlsJukeboxReceipt for SegmentReceipt {
    async fn delivered(&self, digest: [u8; 32]) {
        let mut receipts = self.attempt.receipts.lock().await;
        if receipts.completed {
            return;
        }
        if let Some(expected) = &receipts.expected {
            if !expected
                .get(&self.name)
                .is_some_and(|source| receipts.matches(&self.name, source, &digest))
            {
                return;
            }
        } else {
            // The producer may still have the final segment open. Only a file
            // already published in its manifest can confirm the first start.
            if !receipts.running {
                return;
            }
            let Some(duration) = published_duration(&self.attempt.dir, &self.name).await else {
                return;
            };
            if segment_digest(&self.attempt.dir.join(&self.name)).await != Some(digest) {
                return;
            }
            receipts
                .published_durations
                .insert(self.name.clone(), duration);
        }
        receipts.observed.insert(self.name.clone(), digest);
        self.attempt.record(&mut receipts).await;
    }
}

impl Attempt {
    pub(super) async fn normalize(
        &self,
        path: &Path,
        name: &str,
        state: &mut super::TsContinuityState,
    ) -> std::io::Result<()> {
        let mut receipts = self.receipts.lock().await;
        if let Some((before, after)) =
            super::normalize_ts_file_continuity(path, state, true).await?
        {
            receipts.normalized.insert(name.to_owned(), (before, after));
        }
        Ok(())
    }

    async fn record(&self, receipts: &mut Receipts) {
        let Some(observation) = receipts.observation(self.terminal) else {
            return;
        };
        let now = ersatzrs_time::Utc::now();
        if !receipts.started {
            if let Err(error) = self
                .ledger
                .observe(self.item, PlaybackObservation::Started, now)
                .await
            {
                tracing::warn!(item_id=self.item, %error, "could not record HLS jukebox start");
                return;
            }
            receipts.started = true;
        }
        if observation == PlaybackObservation::Completed {
            match self.ledger.observe(self.item, observation, now).await {
                Ok(()) => receipts.completed = true,
                Err(error) => {
                    tracing::warn!(item_id=self.item, %error, "could not record HLS jukebox completion");
                }
            }
        }
    }

    /// Register the actual successful producer's files before the next process
    /// starts. Responses already consumed and late viewers share the same receipt set.
    pub(super) async fn finish(
        self: &Arc<Self>,
        claims: &Mutex<SegmentClaims>,
        baseline: &HashSet<String>,
        success: bool,
    ) {
        let mut receipts = self.receipts.lock().await;
        receipts.running = false;
        let expected = if success {
            output_digests(
                &self.dir,
                baseline,
                self.duration,
                self.output_rate,
                &receipts,
            )
            .await
        } else {
            None
        };
        if let Ok(mut claims) = claims.lock() {
            for name in expected.iter().flat_map(HashMap::keys) {
                claims.completed.insert(name.clone(), self.clone());
            }
            claims.active = None;
        }
        receipts.expected = expected;
        self.record(&mut receipts).await;
    }
}

async fn published_duration(dir: &Path, name: &str) -> Option<Duration> {
    let playlist = tokio::fs::read_to_string(dir.join("live.m3u8"))
        .await
        .ok()?;
    let segment = parsed_playlist_segments(&playlist)
        .into_iter()
        .find(|seg| seg.uri == name)?;
    parse_extinf_duration(&segment.extinf_line)?
        .to_std()
        .ok()
        .filter(|duration| !duration.is_zero())
}

async fn output_digests(
    dir: &Path,
    baseline: &HashSet<String>,
    minimum: Duration,
    output_rate: Option<super::FrameRate>,
    receipts: &Receipts,
) -> Option<Digests> {
    let playlist = tokio::fs::read_to_string(dir.join("live.m3u8"))
        .await
        .ok()?;
    let mut total = Duration::ZERO;
    let mut expected = Digests::new();
    for segment in parsed_playlist_segments(&playlist) {
        if baseline.contains(&segment.uri) {
            continue;
        }
        if !is_media_segment(&segment.uri) || expected.contains_key(&segment.uri) {
            return None;
        }
        let duration = parse_extinf_duration(&segment.extinf_line)?.to_std().ok()?;
        if duration.is_zero() {
            return None;
        }
        total = total.checked_add(duration)?;
        // Long real-time programmes can outlive the on-disk segment window.
        // Each earlier receipt was already checked against this producer's
        // published bytes before the ordinary HLS cleanup retired the file.
        let digest = match receipts.observed.get(&segment.uri) {
            Some(verified) => *verified,
            None => segment_digest(&dir.join(&segment.uri)).await?,
        };
        expected.insert(segment.uri, digest);
    }
    // The rolling manifest can also retire entries before a long clip ends.
    // Count each already verified segment once across the two windows.
    for (name, duration) in &receipts.published_durations {
        if !expected.contains_key(name) {
            expected.insert(name.clone(), *receipts.observed.get(name)?);
            total = total.checked_add(*duration)?;
        }
    }
    let enough = total >= minimum
        || output_rate.is_some_and(|rate| rate.is_sub_frame(minimum.saturating_sub(total)));
    if !enough {
        tracing::debug!(
            needed_ms = minimum.as_millis(),
            produced_ms = total.as_millis(),
            "jukebox HLS producer ended before the requested boundary"
        );
    }
    (!minimum.is_zero() && !expected.is_empty() && enough).then_some(expected)
}

async fn segment_digest(path: &Path) -> Option<[u8; 32]> {
    let mut file = tokio::fs::File::open(path).await.ok()?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0; 32768];
    let mut length = 0_u64;
    loop {
        let n = file.read(&mut buffer).await.ok()?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
        length += n as u64;
    }
    if length == 0 {
        return None;
    }
    Some(digest.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Executor;

    async fn publish_fixture(dir: &Path) {
        tokio::fs::write(dir.join("live.m3u8"), "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PROGRAM-DATE-TIME:2026-01-01T00:00:00.000Z\n#EXTINF:4.000,\nlive0000.ts\n#EXTINF:4.000,\nlive0001.ts\n#EXTINF:3.000,\nlive0002.ts\n").await.unwrap();
        tokio::fs::write(dir.join("live0001.ts"), b"first")
            .await
            .unwrap();
        tokio::fs::write(dir.join("live0002.ts"), b"last")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn jukebox_segments_require_matched_public_bytes_and_a_complete_terminal_producer() {
        let dir = tempfile::tempdir().unwrap();
        publish_fixture(dir.path()).await;
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        pool.execute(r#"CREATE TABLE "JukeboxRequest" ("PlayoutItemId" INTEGER, "State" TEXT, "UpdatedAt" TEXT, "Reason" TEXT);
            INSERT INTO "JukeboxRequest" VALUES(30,'Queued',NULL,NULL);"#).await.unwrap();
        let state = || {
            sqlx::query_scalar::<_, String>(r#"SELECT "State" FROM "JukeboxRequest""#)
                .fetch_one(&pool)
        };
        let baseline = HashSet::from(["live0000.ts".to_owned()]);
        let claims = Mutex::new(SegmentClaims::default());
        let begin = |duration, terminal| {
            claims
                .lock()
                .unwrap()
                .begin(
                    dir.path(),
                    Some(&baseline),
                    Some(Claim {
                        pool: &pool,
                        output_rate: None,
                        item: 30,
                        duration: Duration::from_secs(duration),
                        terminal,
                    }),
                )
                .unwrap()
        };
        let receipt = |name| claims.lock().unwrap().receipt(name);
        let short = begin(8, true);
        assert!(receipt("live0000.ts").is_none());
        assert!(receipt("../live0002.ts").is_none());
        receipt("live0001.ts")
            .unwrap()
            .delivered(Sha256::digest(b"unrelated slate").into())
            .await;
        assert_eq!(state().await.unwrap(), "Queued");
        receipt("live0001.ts")
            .unwrap()
            .delivered(Sha256::digest(b"first").into())
            .await;
        assert_eq!(state().await.unwrap(), "Playing");
        short.finish(&claims, &baseline, true).await;
        assert!(receipt("live0001.ts").is_none());
        assert_eq!(state().await.unwrap(), "Playing");

        let burst = begin(7, false);
        burst.finish(&claims, &baseline, true).await;
        for (name, bytes) in [("live0001.ts", "first"), ("live0002.ts", "last")] {
            receipt(name)
                .unwrap()
                .delivered(Sha256::digest(bytes.as_bytes()).into())
                .await;
        }
        assert_eq!(state().await.unwrap(), "Playing");
        let mut packet = [0; super::super::TS_PACKET_SIZE];
        packet[..4].copy_from_slice(&[0x47, 0x01, 0x00, 0x10]);
        let original = packet.repeat(2);
        let last = dir.path().join("live0002.ts");
        tokio::fs::write(&last, &original).await.unwrap();
        let terminal = begin(7, true);
        receipt("live0001.ts")
            .unwrap()
            .delivered(Sha256::digest(b"first").into())
            .await;
        tokio::fs::remove_file(dir.path().join("live0001.ts"))
            .await
            .unwrap();
        tokio::fs::write(dir.path().join("live.m3u8"), "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:2\n#EXTINF:3.000,\nlive0002.ts\n").await.unwrap();
        terminal.finish(&claims, &baseline, true).await;
        terminal
            .normalize(
                &last,
                "live0002.ts",
                &mut super::super::TsContinuityState::default(),
            )
            .await
            .unwrap();
        let normalized = tokio::fs::read(last).await.unwrap();
        assert_ne!(original, normalized);
        receipt("live0002.ts")
            .unwrap()
            .delivered(Sha256::digest(b"unrelated slate").into())
            .await;
        assert_eq!(state().await.unwrap(), "Playing");
        receipt("live0002.ts")
            .unwrap()
            .delivered(Sha256::digest(&normalized).into())
            .await;
        assert_eq!(state().await.unwrap(), "Played");
    }
}
