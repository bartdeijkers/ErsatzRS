//! Match the Next worker's private producer records to actual public responses.
use crate::{db::DbPool, repositories::SqliteJukeboxRepository};
use async_trait::async_trait;
use ersatzrs_core::{hls::HlsJukeboxReceipt, repositories::jukebox::JukeboxRepository};
use ersatzrs_domain::jukebox::PlaybackObservation;
use serde::Deserialize;
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tokio::{io::AsyncReadExt, sync::Mutex};

pub(super) const FILE: &str = "jukebox-v1/observations.json";

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
struct Claim {
    request: i64,
    item: i64,
}

#[derive(Clone, PartialEq, Eq, Deserialize)]
struct Segment {
    claim: Claim,
    digest: [u8; 32],
    terminal: bool,
}

#[derive(Deserialize)]
struct Report {
    segments: HashMap<String, Segment>,
    failures: HashMap<i64, Claim>,
}

pub(super) struct Tracker {
    path: PathBuf,
    pool: DbPool,
    channel: i64,
    delivered: Mutex<HashMap<String, Segment>>,
}

impl Tracker {
    pub(super) fn new(output: &std::path::Path, pool: DbPool, channel: i64) -> Arc<Self> {
        Arc::new(Self {
            path: output.join(FILE),
            pool,
            channel,
            delivered: Mutex::default(),
        })
    }

    async fn report(&self) -> Option<Report> {
        const LIMIT: u64 = 128 * 1024;
        let mut bytes = Vec::new();
        tokio::fs::File::open(&self.path)
            .await
            .ok()?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .await
            .ok()?;
        if bytes.len() as u64 > LIMIT {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }

    pub(super) async fn receipt(
        self: &Arc<Self>,
        name: &str,
    ) -> Option<Arc<dyn HlsJukeboxReceipt>> {
        if std::path::Path::new(name).extension() != Some(std::ffi::OsStr::new("ts")) {
            return None;
        }
        let segment = self.report().await?.segments.remove(name)?;
        Some(Arc::new(Receipt {
            tracker: self.clone(),
            name: name.to_owned(),
            segment,
        }))
    }

    async fn observe(&self, claim: Claim, observation: PlaybackObservation) -> bool {
        // Mirrors and other channels can project the same source occurrence.
        let linked = sqlx::query_scalar::<_, bool>(r#"SELECT EXISTS(SELECT 1 FROM "JukeboxRequest"
            WHERE "Id"=? AND "ChannelId"=? AND "PlayoutItemId"=? AND "State" IN ('Queued','Playing'))"#)
            .bind(claim.request).bind(self.channel).bind(claim.item).fetch_one(&self.pool).await;
        match linked {
            Ok(false) => true,
            Ok(true) => SqliteJukeboxRepository(self.pool.clone())
                .observe(claim.item, observation, ersatzrs_time::Utc::now())
                .await
                .is_ok(),
            Err(_) => false,
        }
    }

    pub(super) async fn reconcile(&self) {
        // Preserve receipts arriving as the worker publishes a newer report.
        let mut delivered = self.delivered.lock().await;
        let Some(report) = self.report().await else {
            return;
        };
        delivered.retain(|name, seen| {
            report
                .segments
                .get(name)
                .is_some_and(|s| s.digest == seen.digest && s.claim == seen.claim)
        });
        for claim in report.failures.values() {
            self.observe(*claim, PlaybackObservation::PlaybackFailed)
                .await;
        }
        for (name, seen) in delivered.iter_mut() {
            if let Some(record) = report.segments.get(name) {
                if record.terminal
                    && !seen.terminal
                    && self
                        .observe(record.claim, PlaybackObservation::Started)
                        .await
                    && self
                        .observe(record.claim, PlaybackObservation::Completed)
                        .await
                {
                    seen.terminal = true;
                }
            }
        }
    }
}

struct Receipt {
    tracker: Arc<Tracker>,
    name: String,
    segment: Segment,
}

#[async_trait]
impl HlsJukeboxReceipt for Receipt {
    async fn delivered(&self, digest: [u8; 32]) {
        if self.segment.digest != digest {
            return;
        }
        let mut delivered = self.tracker.delivered.lock().await;
        if delivered
            .get(&self.name)
            .is_some_and(|s| s.claim == self.segment.claim && s.digest == digest && s.terminal)
        {
            return;
        }
        let started = self
            .tracker
            .observe(self.segment.claim, PlaybackObservation::Started)
            .await;
        let mut seen = self.segment.clone();
        seen.terminal = started
            && seen.terminal
            && self
                .tracker
                .observe(seen.claim, PlaybackObservation::Completed)
                .await;
        delivered.insert(self.name.clone(), seen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Executor;

    #[tokio::test]
    async fn jukebox_next_links_delivered_bytes_to_channel_and_terminal_worker_evidence() {
        let root = tempfile::tempdir().unwrap();
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        db.execute(r"CREATE TABLE JukeboxRequest(Id INTEGER, ChannelId INTEGER, PlayoutItemId INTEGER, State TEXT, Reason TEXT, UpdatedAt TEXT);
            INSERT INTO JukeboxRequest VALUES(1,2,31,'Queued',NULL,NULL),(2,2,32,'Queued',NULL,NULL)").await.unwrap();
        let state = |id| {
            sqlx::query_scalar::<_, String>("SELECT State FROM JukeboxRequest WHERE Id=?")
                .bind(id)
                .fetch_one(&db)
        };
        let source = Tracker::new(root.path(), db.clone(), 2);
        let mirror = Tracker::new(root.path(), db.clone(), 3);
        let file = root.path().join(FILE);
        tokio::fs::create_dir(file.parent().unwrap()).await.unwrap();
        let report = |terminal| {
            serde_json::json!({"segments":{"live000001.ts":{
            "claim":{"request":1,"item":31},"digest":vec![8;32],"terminal":terminal
        }},"failures":{"2":{"request":2,"item":32}}})
            .to_string()
        };
        tokio::fs::write(&file, report(false)).await.unwrap();
        mirror
            .receipt("live000001.ts")
            .await
            .unwrap()
            .delivered([8; 32])
            .await;
        source
            .receipt("live000001.ts")
            .await
            .unwrap()
            .delivered([9; 32])
            .await;
        assert_eq!(state(1).await.unwrap(), "Queued");
        source
            .receipt("live000001.ts")
            .await
            .unwrap()
            .delivered([8; 32])
            .await;
        assert_eq!(state(1).await.unwrap(), "Playing");
        tokio::fs::write(&file, report(true)).await.unwrap();
        source.reconcile().await;
        assert_eq!(state(1).await.unwrap(), "Played");
        assert_eq!(state(2).await.unwrap(), "Failed");
        assert!(source.receipt("fallback.ts").await.is_none());
    }
}
