use super::{common, seed_catalog};
use ersatzrs_core::repositories::{CollectionRepository, PlaybackOverrides, PlaylistItemInsert};
use ersatzrs_infra::{jukebox_viewer, repositories::make_repositories};
use sqlx::Executor;

#[tokio::test]
async fn artist_additions_edit_individual_clips_before_first_jukebox_publication() {
    let pool = common::test_db().await;
    seed_catalog(&pool).await;
    let repo = make_repositories(pool.clone()).collection;
    let id = repo.save_admin(0, "New repertoire", true).await.unwrap();
    let default = PlaybackOverrides::default();
    let custom = PlaybackOverrides {
        preferred_audio_language_code: Some("nl".into()),
        ..Default::default()
    };
    repo.add_collection_items_admin(id, &[1], &custom)
        .await
        .unwrap();
    assert_eq!(
        repo.add_collection_items_admin(id, &[100, 100, 11], &default)
            .await
            .unwrap(),
        1
    );
    repo.add_default_item(id, 100).await.unwrap();
    let members = || {
        sqlx::query_as::<_, (i64, Option<String>)>(
        "SELECT MediaItemId,PreferredAudioLanguageCode FROM CollectionItem WHERE CollectionId=? ORDER BY MediaItemId",
    ).bind(id)
    };
    assert_eq!(
        members().fetch_all(&pool).await.unwrap(),
        [(1, Some("nl".into())), (11, None)]
    );
    assert!(jukebox_viewer::collection_catalog(&pool, id)
        .await
        .unwrap()
        .is_none());

    common::seed_media_item(&pool, 12, 1).await;
    sqlx::query("INSERT INTO MusicVideo(Id,ArtistId) VALUES (12,100)")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(members().fetch_all(&pool).await.unwrap().len(), 2);
    assert_eq!(
        repo.add_collection_items_admin(id, &[100], &default)
            .await
            .unwrap(),
        1
    );
    repo.remove_item(id, 11).await.unwrap();
    assert_eq!(
        members().fetch_all(&pool).await.unwrap(),
        [(1, Some("nl".into())), (12, None)]
    );

    let ordinary = repo.save_admin(0, "Ordinary", false).await.unwrap();
    repo.add_default_item(ordinary, 100).await.unwrap();
    assert_eq!(
        repo.get_with_items(ordinary).await.unwrap().media_item_ids,
        [100]
    );
    pool.execute(
        "INSERT INTO PlaylistGroup(Id,Name) VALUES(2,'list');
        INSERT INTO Playlist(Id,Name,PlaylistGroupId,IsSystem) VALUES(2,'list',2,0)",
    )
    .await
    .unwrap();
    repo.add_playlist_items_admin(
        2,
        &[PlaylistItemInsert {
            collection_type: 3,
            media_item_id: 100,
            playback: default,
            pinned_stream_selection: None,
        }],
    )
    .await
    .unwrap();
    let playlist_row: (i64, i64) =
        sqlx::query_as("SELECT CollectionType,MediaItemId FROM PlaylistItem WHERE PlaylistId=2")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(playlist_row, (3, 100));
}
