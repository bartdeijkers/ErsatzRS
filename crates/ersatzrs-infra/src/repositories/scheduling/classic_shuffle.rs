//! SQL grouping inputs and bounded show-specific scripts for Classic Shuffle.
//! See ErsatzTV `PlayoutBuilder.GetGroupedMediaItemsForShuffle` and
//! `Infrastructure/Scheduling/MultiEpisodeShuffleCollectionEnumerator.cs`.
use super::{scheduling_item_key, SqliteSchedulingContentRepository};
use crate::repositories::common::{decode_bool_column, decode_enum_column};
use crate::repositories::SqlxResultExt as _;
use ersatzrs_core::{
    repositories::Result,
    scheduling::{
        classic_schedule_item_key, order_classic_member, ClassicShuffleInputs,
        SchedulingMediaItem as Media,
    },
};
use ersatzrs_domain::{
    CollectionType, EntityId, PlaybackOrder, ProgramSchedule, ProgramScheduleItem,
};
use sqlx::Row;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
use tokio::{io::AsyncReadExt as _, sync::Semaphore};

impl SqliteSchedulingContentRepository {
    pub(super) async fn classic_media(
        &self,
        schedule: &ProgramSchedule,
        schedule_items: &[ProgramScheduleItem],
    ) -> Result<(BTreeMap<String, Vec<Media>>, ClassicShuffleInputs)> {
        let mut classic_shuffle = ClassicShuffleInputs {
            keep_parts: schedule.keep_multi_part_episodes_together,
            collections_as_shows: schedule.treat_collections_as_shows,
            ..Default::default()
        };
        let mut media_by_key = BTreeMap::new();
        for item in schedule_items {
            let key = classic_schedule_item_key(item);
            if classic_shuffle.members.contains_key(&key) {
                continue;
            }
            let media = if let Some(id) = item.multi_collection_id.filter(|_| {
                item.collection_type == CollectionType::MultiCollection
                    && matches!(
                        item.playback_order,
                        PlaybackOrder::Shuffle | PlaybackOrder::MultiEpisodeShuffle
                    )
            }) {
                let units = self.shuffle_members(id).await?;
                let media = units.iter().flatten().cloned().collect();
                classic_shuffle.members.insert(key.clone(), units);
                media
            } else {
                self.items_for_program_schedule_item(item).await?
            };
            if let Some(id) = item.media_item_id.filter(|_| {
                !classic_shuffle.parts.contains_key(&key)
                    && item.collection_type == CollectionType::TelevisionShow
                    && item.playback_order == PlaybackOrder::MultiEpisodeShuffle
            }) {
                let folder =
                    crate::file_system_layout::scripts_folder().join("multi-episode-shuffle");
                if let Some(parts) = self.show_parts(id, &media, &folder).await? {
                    classic_shuffle.parts.insert(key.clone(), parts);
                }
            }
            media_by_key.insert(key, media);
        }
        Ok((media_by_key, classic_shuffle))
    }

    async fn shuffle_members(&self, id: EntityId) -> Result<Vec<Vec<Media>>> {
        let rows = sqlx::query(
            r#"SELECT 0 AS "Smart", m."CollectionId" AS "Child",
           m."ScheduleAsGroup", m."PlaybackOrder", c."UseCustomPlaybackOrder" AS "Custom"
           FROM "MultiCollectionItem" m JOIN "Collection" c ON c."Id"=m."CollectionId"
           WHERE m."MultiCollectionId"=?
           UNION ALL SELECT 1, "SmartCollectionId","ScheduleAsGroup","PlaybackOrder",0
           FROM "MultiCollectionSmartItem" WHERE "MultiCollectionId"=?
           ORDER BY "Smart", "Child""#,
        )
        .bind(id)
        .bind(id)
        .fetch_all(&self.0)
        .await
        .repository()?;
        let mut units = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            let child = row.try_get("Child").repository()?;
            let mut media = if decode_bool_column(&row, "Smart")? {
                self.items_for_smart_collection_id(child).await?
            } else {
                self.items_for_collection_id(child).await?
            };
            if media.is_empty() {
                continue;
            }
            if decode_bool_column(&row, "ScheduleAsGroup")? {
                if !decode_bool_column(&row, "Custom")? {
                    let order: PlaybackOrder =
                        decode_enum_column("multi-collection order", &row, "PlaybackOrder")?;
                    order_classic_member(&mut media, order);
                }
                if seen.insert(media.iter().map(scheduling_item_key).collect::<Vec<_>>()) {
                    units.push(media);
                }
            } else {
                for m in media {
                    if seen.insert(vec![scheduling_item_key(&m)]) {
                        units.push(vec![m]);
                    }
                }
            }
        }
        Ok(units)
    }

    async fn show_parts(
        &self,
        id: EntityId,
        media: &[Media],
        folder: &Path,
    ) -> Result<Option<BTreeMap<EntityId, usize>>> {
        let guids = sqlx::query_scalar::<_, String>(
            r#"SELECT g."Guid" FROM "MetadataGuid" g
           JOIN "ShowMetadata" m ON m."Id"=g."ShowMetadataId"
           WHERE m."ShowId"=? AND g."Guid" IS NOT NULL ORDER BY m."Id",g."Id""#,
        )
        .bind(id)
        .fetch_all(&self.0)
        .await
        .repository()?;
        for guid in guids {
            let name = guid.replace("://", "_");
            if name.is_empty() || name.contains(['/', '\\', ':']) || name.starts_with('.') {
                continue;
            }
            let path = folder.join(name).with_extension("js");
            if let Some(script) = read_template(&path).await {
                let episodes = media
                    .iter()
                    .filter(|m| m.show_id == Some(id))
                    .filter_map(|m| Some((m.id, m.season?, m.episode?)))
                    .collect::<Vec<_>>();
                if let Some(parts) = evaluate(script, episodes).await {
                    return Ok(Some(parts));
                }
                tracing::warn!(
                    show_id = id,
                    "Invalid multi-episode shuffle template, using ordinary shuffle"
                );
            }
        }
        Ok(None)
    }
}

async fn read_template(path: &Path) -> Option<String> {
    const MAX: u64 = 256 * 1024;
    let metadata = tokio::fs::symlink_metadata(path).await.ok()?;
    if !metadata.is_file() || metadata.len() > MAX {
        return None;
    }
    let mut script = String::new();
    let len = tokio::fs::File::open(path)
        .await
        .ok()?
        .take(MAX + 1)
        .read_to_string(&mut script)
        .await
        .ok()?;
    (u64::try_from(len).ok()? <= MAX).then_some(script)
}

async fn evaluate(
    script: String,
    episodes: Vec<(EntityId, i32, i32)>,
) -> Option<BTreeMap<EntityId, usize>> {
    static WORKERS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(2)));
    let budget = Duration::from_secs(4);
    let deadline = Instant::now() + budget;
    let permit = tokio::time::timeout(budget, WORKERS.clone().acquire_owned())
        .await
        .ok()?
        .ok()?;
    let task = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let runtime = rquickjs::Runtime::new().ok()?;
        runtime.set_memory_limit(4_000_000);
        runtime.set_max_stack_size(256 * 1024);
        runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
        let context = rquickjs::Context::full(&runtime).ok()?;
        context.with(|ctx| {
            ctx.eval::<(), _>(script).ok()?;
            let count = ctx.eval::<rquickjs::Value, _>("numParts").ok()?.as_int()?;
            let count = usize::try_from(count).ok()?;
            if count == 0 || count > episodes.len() {
                return None;
            }
            let function = ctx
                .globals()
                .get::<_, rquickjs::Function>("partNumberForEpisode")
                .ok()?;
            let mut sizes = vec![0usize; count];
            let mut parts = BTreeMap::new();
            for (id, season, episode) in episodes {
                if Instant::now() >= deadline {
                    return None;
                }
                let value: rquickjs::Value = function.call((season, episode)).ok()?;
                if !value.is_number() {
                    continue;
                }
                let part = usize::try_from(value.as_int()?).ok()?;
                *sizes.get_mut(part.checked_sub(1)?)? += 1;
                parts.insert(id, part);
            }
            // Never drop or duplicate media to pad unequal part buckets.
            (sizes[0] > 0 && sizes.iter().all(|n| *n == sizes[0])).then_some(parts)
        })
    });
    tokio::time::timeout(deadline.saturating_duration_since(Instant::now()), task)
        .await
        .ok()?
        .ok()?
}
