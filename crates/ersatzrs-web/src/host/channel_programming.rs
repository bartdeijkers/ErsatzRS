//! Drive one durable package step at a time outside the upload request.
//! Managed publication already owns the scan, verification and rollback.
use ersatzrs_app::{commands::PublishAddonMediaList, ApplicationServices};
use ersatzrs_infra::{
    addon_media_list::managed_runtime_context,
    channel_package::{
        playout::{self, BuildError},
        programming::{Action, Error, Job},
    },
    db::DbPool,
};
use ersatzrs_scanner::channel_packages::{self, Issue, Resolved};
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

pub(super) async fn run(pool: DbPool, app: Arc<ApplicationServices>, shutdown: CancellationToken) {
    let mut interval = tokio::time::interval(Duration::from_millis(500));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            ()=shutdown.cancelled()=>return,
            _=interval.tick()=>{}
        }
        tokio::select! {
            ()=shutdown.cancelled()=>return,
            result=process(&pool,&app)=> {
                if let Err(error)=result {
                    tracing::warn!(%error,"channel package step interrupted");
                }
            }
        }
    }
}

async fn process(pool: &DbPool, app: &ApplicationServices) -> Result<(), Error> {
    let Some(job) = Job::claim(pool).await? else {
        return Ok(());
    };
    let step = Box::pin(advance(&job, pool, app));
    tokio::pin!(step);
    loop {
        tokio::select! {
            result=&mut step=>return match result{
                Err(Error::Publication)=>job.fail("publication").await,
                Err(Error::Storage)=>job.retry("storage").await,
                other=>other
            },
            ()=tokio::time::sleep(Duration::from_secs(30))=>job.heartbeat().await?
        }
    }
}

async fn advance(job: &Job, pool: &DbPool, app: &ApplicationServices) -> Result<(), Error> {
    match job.action().await? {
        Action::RefreshQueued => {
            // The refresh intent and playlist were committed together.
            // A missed dispatch is also recovered by scheduled maintenance.
            if app.retry_pending_scan_playout_refreshes().await.is_err() {
                tracing::warn!("package playout refresh awaits scheduled dispatch");
            }
            Ok(())
        }
        Action::Done => Ok(()),
        Action::ReadFeed => job.read_feed().await,
        Action::Resolve(item) => {
            match channel_packages::resolve(pool, &managed_runtime_context(), &item)
                .await
                .map_err(|_| Error::Storage)?
            {
                Ok(found) => {
                    job.record(&item, &found.addon_id, &found.entry, false)
                        .await
                }
                Err(Issue::Busy) => job.wait().await,
                Err(issue) => job.reject(&item, issue.code()).await,
            }
        }
        Action::Enrich(item, addon_id, entry) => {
            let mut found = Resolved {
                addon_id,
                entry: *entry,
            };
            match channel_packages::enrich(pool, &managed_runtime_context(), &item, &mut found)
                .await
                .map_err(|_| Error::Storage)?
            {
                Ok(()) => job.record(&item, &found.addon_id, &found.entry, true).await,
                Err(Issue::Busy) => job.wait().await,
                Err(issue) => job.reject(&item, issue.code()).await,
            }
        }
        Action::Publish { list_id, revision } => {
            let command = PublishAddonMediaList {
                id: list_id,
                saved_revision: revision,
            };
            if Box::pin(app.publish_addon_media_list(command))
                .await
                .is_err()
            {
                job.publication_failed(list_id).await
            } else {
                job.wait().await
            }
        }
        Action::Build {
            channel,
            sha,
            media,
        } => {
            let locker = app.operations().entity_locker();
            match Box::pin(playout::build(pool, &locker, channel, &sha, &media)).await {
                Ok(id) => job.activate(id, &media).await,
                Err(BuildError::Busy) => job.wait().await,
                Err(BuildError::Storage) => job.retry("storage").await,
                Err(BuildError::Conflict) => job.fail("channel_changed").await,
                Err(BuildError::NoPlayableItems | BuildError::Failed) => job.fail("playout").await,
            }
        }
    }
}
