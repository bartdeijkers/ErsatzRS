use std::io::{Cursor, Read};

use ersatzrs_core::repositories::GraphicsRepository;
use ersatzrs_domain::{
    element_groups::GroupChoice, GraphicsElement, GraphicsElementConfig, GraphicsElementKind,
    TextGraphicsConfig,
};

use super::*;

async fn fixture() -> SqliteElementGroupRepository {
    let pool = crate::db::init("sqlite::memory:").await.unwrap();
    sqlx::raw_sql(r#"
        INSERT INTO Resolution (Id,Name,Width,Height) VALUES (1,'HD',1920,1080);
        INSERT INTO FFmpegProfile (Id,AudioBitrate,AudioBufferSize,AudioChannels,AudioFormat,
            AudioSampleRate,BitDepth,HardwareAcceleration,Name,NormalizeLoudnessMode,ResolutionId,
            ScalingBehavior,ThreadCount,VaapiDriver,VideoBitrate,VideoBufferSize,VideoFormat)
            VALUES (1,192,0,2,0,48000,8,0,'Studio',0,1,0,0,0,4000,0,0);
        INSERT INTO Channel (Id,UniqueId,Number,SortNumber,Name,"Group",FFmpegProfileId,StreamingMode,
            StreamSelectorMode,SubtitleMode,MusicVideoCreditsMode,SongVideoMode,PlayoutSource,
            PlayoutMode,TranscodeMode,IdleBehavior,IsEnabled,ShowInEpg)
            VALUES (1,'00000000-0000-0000-0000-000000000001','1',1.0,'One','TV',1,0,0,0,0,0,0,0,0,0,1,1),
                   (2,'00000000-0000-0000-0000-000000000002','2',2.0,'Two','TV',1,0,0,0,0,0,0,0,0,0,1,1);
        INSERT INTO TeletextElement (Id,Name,SourceFormat,SourceFileName,Document,PageNumber,
            SubpageCount,CycleSeconds,Bindings,Revision,UpdatedAt)
            VALUES (1,'Index',1,'private.tti',X'504E2C31303030300D0A',256,1,10,'[]',1,'2026-01-01'),
                   (2,'Now',1,'private.tti',X'504E2C31303130300D0A',257,1,10,'[]',1,'2026-01-01'),
                   (3,'Other',1,'private.tti',X'504E2C31303030300D0A',256,1,10,'[]',1,'2026-01-01'),
                   (4,'Other now',1,'private.tti',X'504E2C31303130300D0A',257,1,10,'[]',1,'2026-01-01');
    "#).execute(&pool).await.unwrap();
    crate::repositories::SqliteGraphicsRepository(pool.clone())
        .create_element(&GraphicsElement {
            name: "Banner".into(),
            kind: GraphicsElementKind::Text,
            config: GraphicsElementConfig::Text(TextGraphicsConfig {
                text: Some("News".into()),
                ..Default::default()
            }),
            path: Some("private/banner.yml".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    SqliteElementGroupRepository(pool)
}

fn draft(name: &str, pages: &[i64], channels: &[i64]) -> GroupDraft {
    GroupDraft {
        name: name.into(),
        teletext: pages.to_vec(),
        channels: channels.to_vec(),
        ..Default::default()
    }
}

async fn save(store: &SqliteElementGroupRepository, proposed: &GroupDraft) -> GroupDraft {
    let review = store.review(proposed).await.unwrap();
    assert!(review.ready, "{review:?}");
    let id = store.save(proposed, &review.token).await.unwrap();
    store
        .catalog()
        .await
        .unwrap()
        .groups
        .into_iter()
        .find(|g| g.id == id)
        .unwrap()
}

#[tokio::test]
async fn migration_creates_reviewed_membership_and_rejects_stale_and_duplicate_changes() {
    let store = fixture().await;
    let mut group = save(&store, &draft("News desk", &[1], &[])).await;
    assert!(store
        .review(&draft("  NEWS   desk ", &[2], &[]))
        .await
        .is_err());
    assert!(store
        .review(&draft("Same page", &[1, 3], &[]))
        .await
        .is_err());
    group.channels = vec![1, 2];
    let stale_review = store.review(&group).await.unwrap();
    sqlx::query("INSERT INTO ChannelTeletextElement(ChannelId,TeletextElementId) VALUES (2,3)")
        .execute(&store.0)
        .await
        .unwrap();
    assert!(store.save(&group, &stale_review.token).await.is_err());
    assert!(store.catalog().await.unwrap().groups[0].channels.is_empty());
    let review = store.review(&group).await.unwrap();
    assert!(!review.ready);
    assert!(store.save(&group, &review.token).await.is_err());
    group.choices = vec![GroupChoice {
        channel_id: 2,
        element_id: 1,
        page: None,
    }];
    let current = save(&store, &group).await;
    assert_eq!(current.channels, [1]);
    assert!(store.review(&group).await.is_err());
    let mut illegal = current.clone();
    illegal.choices.push(GroupChoice {
        channel_id: 1,
        element_id: 1,
        page: None,
    });
    assert!(store.review(&illegal).await.is_err());
}

#[tokio::test]
async fn two_collisions_reserve_distinct_pages_and_share_the_previous_override() {
    let store = fixture().await;
    save(&store, &draft("Comedy", &[3, 4], &[1])).await;
    let mut music = draft("Music", &[1, 2], &[1]);
    let review = store.review(&music).await.unwrap();
    assert_eq!(
        review
            .conflicts
            .iter()
            .map(|p| p.proposal)
            .collect::<Vec<_>>(),
        [0x110, 0x111]
    );
    for c in review.conflicts {
        music.choices.push(GroupChoice {
            channel_id: 1,
            element_id: c.element_id,
            page: Some(c.proposal),
        });
    }
    let mut music = save(&store, &music).await;
    let mut guide = draft("Guide", &[2], &[1]);
    let conflict = store.review(&guide).await.unwrap().conflicts.remove(0);
    assert!(conflict.reuse);
    assert_eq!(conflict.proposal, 0x111);
    guide.choices = vec![GroupChoice {
        channel_id: 1,
        element_id: 2,
        page: Some(0x111),
    }];
    save(&store, &guide).await;
    music.channels.clear();
    let review = store.review(&music).await.unwrap();
    assert_eq!(review.impacts[0].retained, [2]);
    assert_eq!(review.impacts[0].retained_pages[0].page, Some(0x111));
    save(&store, &music).await;
    let pages:Vec<(i64,i64)>=sqlx::query_as("SELECT TeletextElementId,PageNumber FROM ChannelTeletextElement WHERE TeletextElementId IN (1,2)")
        .fetch_all(&store.0).await.unwrap();
    assert_eq!(pages, [(2, 0x111)]);
}

#[tokio::test]
async fn database_error_on_second_channel_rolls_back_every_side_effect() {
    let store = fixture().await;
    let proposed = draft("Atomic", &[1], &[1, 2]);
    let review = store.review(&proposed).await.unwrap();
    assert!(review.ready);
    sqlx::raw_sql("CREATE TRIGGER FailSecond BEFORE INSERT ON ElementGroupChannel WHEN NEW.ChannelId=2 BEGIN SELECT RAISE(ABORT,'test failure'); END;")
        .execute(&store.0).await.unwrap();
    assert!(store.save(&proposed, &review.token).await.is_err());
    let snapshot = store.catalog().await.unwrap();
    assert!(snapshot.groups.is_empty());
    assert!(!snapshot.channels.iter().any(|c| c.pending));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM ChannelTeletextElement")
            .fetch_one(&store.0)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn export_is_bound_to_definitions_and_omits_channel_state_and_source_paths() {
    let store = fixture().await;
    let mut proposed = draft("Weather", &[1, 2], &[1]);
    proposed.graphics = vec![store.catalog().await.unwrap().graphics[0].id];
    let group = save(&store, &proposed).await;
    sqlx::query("UPDATE TeletextElement SET Document=? WHERE Id=1")
        .bind(b"DE,private-source\r\nPN,10000\r\nOL,1,\x1bAHello\r\n".as_slice())
        .execute(&store.0)
        .await
        .unwrap();
    let snapshot = store.catalog().await.unwrap().snapshot;
    let token = store.prepare_export(group.id, &snapshot).await.unwrap();
    let bundle = store.export(group.id, &token).await.unwrap();
    assert_eq!(bundle.filename, "element-group-1-weather.zip");
    let mut zip = zip::ZipArchive::new(Cursor::new(bundle.bytes)).unwrap();
    assert_eq!(zip.len(), 3);
    let mut manifest = String::new();
    zip.by_name("manifest.json")
        .unwrap()
        .read_to_string(&mut manifest)
        .unwrap();
    assert!(!manifest.contains("private"));
    assert!(!manifest.contains("channels"));
    let data: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(data["teletext"][0]["page"], "100");
    assert_eq!(data["graphics"][0]["name"], "Banner");
    let mut page = Vec::new();
    zip.by_name("teletext/page-1.tti")
        .unwrap()
        .read_to_end(&mut page)
        .unwrap();
    assert_eq!(page, b"PN,10000\r\nOL,1,\x1bAHello\r\n");
    sqlx::query("UPDATE GraphicsElement SET Name='Changed'")
        .execute(&store.0)
        .await
        .unwrap();
    assert!(store.export(group.id, &token).await.is_err());
}

#[tokio::test]
async fn changed_catalog_labels_require_a_fresh_preview() {
    let store = fixture().await;
    let mut group = draft("News", &[1], &[1]);
    group.catalog_token = store.catalog().await.unwrap().snapshot;
    let token = store.review(&group).await.unwrap().token;
    sqlx::query("UPDATE Channel SET Name='Changed' WHERE Id=1")
        .execute(&store.0)
        .await
        .unwrap();
    assert!(store.review(&group).await.is_err());
    assert!(store.save(&group, &token).await.is_err());
    group.catalog_token = store.catalog().await.unwrap().snapshot;
    save(&store, &group).await;
}

#[tokio::test]
async fn export_rejects_replaced_images_and_invalid_png_files() {
    let store = fixture().await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overlay.png");
    let write_image = |color| {
        let mut bytes = Vec::new();
        let encoder = png::Encoder::new(&mut bytes, 1, 1);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[color]).unwrap();
        writer.finish().unwrap();
        std::fs::write(&path, bytes).unwrap();
    };
    write_image(5);
    let id = crate::repositories::SqliteGraphicsRepository(store.0.clone())
        .create_element(&GraphicsElement {
            name: "Logo".into(),
            kind: GraphicsElementKind::Image,
            config: GraphicsElementConfig::Image(ersatzrs_domain::ImageGraphicsConfig {
                image: Some(path.to_string_lossy().into_owned()),
            }),
            ..Default::default()
        })
        .await
        .unwrap();
    let mut proposed = draft("Images", &[], &[]);
    proposed.graphics = vec![id];
    let group = save(&store, &proposed).await;
    let snapshot = store.catalog().await.unwrap().snapshot;
    let token = store.prepare_export(group.id, &snapshot).await.unwrap();
    store.export(group.id, &token).await.unwrap();
    write_image(10);
    assert!(store.export(group.id, &token).await.is_err());
    let fresh = store.prepare_export(group.id, &snapshot).await.unwrap();
    assert_ne!(fresh, token);
    std::fs::write(&path, b"invalid").unwrap();
    assert!(store.prepare_export(group.id, &snapshot).await.is_err());
    assert!(store.export(group.id, &fresh).await.is_err());
}

#[tokio::test]
async fn delete_only_the_reviewed_unlinked_group_and_keep_elements_and_pending_work() {
    let store = fixture().await;
    let mut group = save(&store, &draft("Headlines", &[1], &[1])).await;
    assert!(store
        .delete_unlinked(group.id, group.revision)
        .await
        .is_err());
    // Simulate prior publication before unlinking the channel.
    sqlx::query("DELETE FROM ElementGroupTeletextPending")
        .execute(&store.0)
        .await
        .unwrap();
    group.channels.clear();
    let free = save(&store, &group).await;
    assert!(store
        .delete_unlinked(group.id, group.revision)
        .await
        .is_err());
    store.delete_unlinked(free.id, free.revision).await.unwrap();
    let data = store.catalog().await.unwrap();
    assert!(data.groups.is_empty());
    assert!(data.channels[0].pending);
    assert_eq!(data.teletext.len(), 4);
    assert_eq!(
        sqlx::query("DELETE FROM TeletextElement WHERE Id=1")
            .execute(&store.0)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
}
