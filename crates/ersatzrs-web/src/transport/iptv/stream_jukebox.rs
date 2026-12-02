//! Observe a finite, requested clip as its bytes leave the direct response.
use axum::body::Body;
use ersatzrs_core::repositories::jukebox::SystemJukeboxClock;
use ersatzrs_domain::jukebox::PlaybackObservation;
use ersatzrs_infra::repositories::SqliteJukeboxRepository;
use futures_util::{stream, StreamExt};
use std::time::Duration;
use tokio::sync::oneshot;

pub(super) struct Playback {
    pub ledger: SqliteJukeboxRepository,
    pub item_id: i64,
    pub expected: Duration,
}

impl Playback {
    async fn record(&self, observation: PlaybackObservation) {
        if let Err(error) = ersatzrs_app::jukebox::observe(
            &self.ledger,
            &SystemJukeboxClock,
            self.item_id,
            observation,
        )
        .await
        {
            tracing::warn!(item_id = self.item_id, ?observation, %error, "jukebox playback observation failed");
        }
    }

    /// The producer reports only successful, byte-matched terminal progress.
    /// Dropping a response before EOF leaves the request available to other
    /// observations of the same item, including other viewers.
    pub fn observe_body(self, body: Body, report: oneshot::Receiver<Option<Duration>>) -> Body {
        let initial = (body.into_data_stream(), self, report, false);
        Body::from_stream(stream::unfold(
            initial,
            |(mut body, playback, report, mut started)| async move {
                if let Some(chunk) = body.next().await {
                    if !started && chunk.as_ref().is_ok_and(|bytes| !bytes.is_empty()) {
                        playback.record(PlaybackObservation::Started).await;
                        started = true;
                    }
                    Some((chunk, (body, playback, report, started)))
                } else {
                    if started
                        && report
                            .await
                            .ok()
                            .flatten()
                            .is_some_and(|produced| produced >= playback.expected)
                    {
                        playback.record(PlaybackObservation::Completed).await;
                    }
                    None
                }
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ersatzrs_infra::repositories::make_repositories;
    use sqlx::Executor;

    #[tokio::test]
    async fn jukebox_body_requires_consumed_output_and_confirmed_media_duration() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        pool.execute(
            r#"CREATE TABLE "JukeboxRequest"
            ("PlayoutItemId" INTEGER, "State" TEXT, "Reason" TEXT, "UpdatedAt" TEXT);
            INSERT INTO "JukeboxRequest" VALUES(11,'Queued',NULL,NULL);"#,
        )
        .await
        .unwrap();
        let ledger = make_repositories(pool.clone()).jukebox;
        let observe = |duration| {
            let (send, receive) = oneshot::channel();
            send.send(duration).unwrap();
            Playback {
                ledger: ledger.clone(),
                item_id: 11,
                expected: Duration::from_secs(3),
            }
            .observe_body(Body::from("media"), receive)
        };
        let state = || {
            sqlx::query_scalar::<_, String>(r#"SELECT "State" FROM "JukeboxRequest""#)
                .fetch_one(&pool)
        };
        drop(observe(Some(Duration::from_secs(3))));
        assert_eq!(state().await.unwrap(), "Queued");
        let mut partial = observe(Some(Duration::from_secs(3))).into_data_stream();
        assert!(partial.next().await.unwrap().is_ok());
        drop(partial);
        assert_eq!(state().await.unwrap(), "Playing");
        for duration in [None, Some(Duration::from_secs(2))] {
            axum::body::to_bytes(observe(duration), 128).await.unwrap();
            assert_eq!(state().await.unwrap(), "Playing");
        }
        axum::body::to_bytes(observe(Some(Duration::from_secs(3))), 128)
            .await
            .unwrap();
        assert_eq!(state().await.unwrap(), "Played");
    }
}
