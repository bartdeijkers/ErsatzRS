//! Package identity must survive ordinary playlist saves and restarts.

use super::{activated, current, open, replace, timeline, BuildError, ACTIVE};
use ersatzrs_core::repositories::CollectionRepository as _;
use ersatzrs_infra::repositories::SqliteCollectionRepository;
use sqlx::Executor as _;

#[tokio::test]
async fn channel_package_refresh_refuses_swapped_repeats_and_preserves_track_edits() {
    let dir = tempfile::tempdir().unwrap();
    let (pool, _) = activated(&dir).await;
    let playlist = sqlx::query_scalar(
        r#"SELECT "PlaylistId" FROM "ChannelPackagePlayout" WHERE "ChannelId"=1"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let repo = SqliteCollectionRepository(pool.clone());
    let mut form = repo
        .get_playlist_editor_admin(playlist)
        .await
        .unwrap()
        .unwrap();
    // Two publisher IDs resolve to the same clip, with separate track choices.
    form.items[0].preferred_audio_language_code = Some("nld".to_owned());
    form.items[2].preferred_audio_language_code = Some("deu".to_owned());
    form.items[2].preferred_subtitle_language_code = Some("fra".to_owned());
    repo.save_playlist_admin(&form).await.unwrap();
    let before = current(&pool).await;
    replace(&pool, ACTIVE).await.unwrap();

    form.items.swap(0, 2);
    form.items[0].index = 0;
    form.items[2].index = 2;
    repo.save_playlist_admin(&form).await.unwrap();
    let edited = current(&pool).await;
    assert_eq!(edited[0], before[2]);
    assert_eq!(edited[2], before[0]);
    let aired = timeline(&pool).await;
    pool.close().await;
    let pool = open(&dir).await;
    assert_eq!(
        replace(&pool, &[("c", 31)]).await,
        Err(BuildError::Conflict)
    );
    assert_eq!(current(&pool).await, edited);
    assert_eq!(timeline(&pool).await, aired);

    // Reversing the edit restores the exact proof. A publisher removal
    // and later return preserve both rows and their independent preferences.
    let repo = SqliteCollectionRepository(pool.clone());
    let mut form = repo
        .get_playlist_editor_admin(playlist)
        .await
        .unwrap()
        .unwrap();
    form.items.swap(0, 2);
    form.items[0].index = 0;
    form.items[2].index = 2;
    repo.save_playlist_admin(&form).await.unwrap();
    replace(&pool, &[("c", 31)]).await.unwrap();
    assert_eq!(current(&pool).await, vec![before[2].clone()]);
    let remaining = repo
        .get_playlist_editor_admin(playlist)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        remaining.items[0]
            .preferred_subtitle_language_code
            .as_deref(),
        Some("fra")
    );
    replace(&pool, ACTIVE).await.unwrap();
    assert_eq!(current(&pool).await, before);
}

#[tokio::test]
async fn channel_package_active_slot_migration_only_adopts_unambiguous_repeats() {
    let dir = tempfile::tempdir().unwrap();
    let (pool, _) = activated(&dir).await;
    let migration =
        include_str!("../../../../migrations/202612182202_channel_package_active_slots.sql");
    // Simulate the previous shape with a real, activated package.
    let previous = r#"ALTER TABLE "ChannelPackagePlayout" DROP COLUMN "OrderedSlots""#;
    // Keep each schema transition on a single connection as in sqlx migrate.
    for ambiguous in [false, true] {
        let mut tx = pool.begin().await.unwrap();
        tx.execute(previous).await.unwrap();
        if ambiguous {
            tx.execute(
                r#"UPDATE "PlaylistItem" SET "PreferredSubtitleLanguageCode"='fra' WHERE "Index"=2"#,
            )
            .await
            .unwrap();
        }
        tx.execute(migration).await.unwrap();
        tx.commit().await.unwrap();
        if ambiguous {
            assert_eq!(
                replace(&pool, &[("a", 31)]).await,
                Err(BuildError::Conflict)
            );
        } else {
            replace(&pool, ACTIVE).await.unwrap();
        }
    }
}
