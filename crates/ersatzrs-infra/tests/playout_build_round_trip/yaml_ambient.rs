use super::*;
use ersatzrs_core::scheduling::SchedulingMediaItem;

fn fixture() -> (String, SchedulingReferenceData) {
    let yaml = r"
content:
  - key: main
    media_item: 1
  - key: ident
sequence:
  - key: break
    items:
      - content: ident
        count: '1'
        disable_watermarks: true
playout:
  - post_roll: true
    sequence: break
  - mid_roll: true
    sequence: break
    expression: 'point = 300 and num = 2 and matched_points = 0'
  - graphics_on: lower-third
    variables:
      title: Next
  - content: main
    count: '1'
  - content: main
    count: '1'
  - content: main
    count: '1'
"
    .to_owned();
    let mut reference = SchedulingReferenceData::default();
    let mut main = SchedulingMediaItem::new(1, Duration::minutes(10));
    main.preferred_audio_language_code = Some("nld".to_owned());
    main.preferred_audio_title = Some("Original".into());
    main.subtitle_mode = Some(ersatzrs_domain::ChannelSubtitleMode::Forced);
    main.preferred_subtitle_language_code = Some("eng".to_owned());
    reference.media_by_key.insert("main".to_owned(), vec![main]);
    reference.media_by_key.insert(
        "ident".to_owned(),
        vec![SchedulingMediaItem::new(2, Duration::minutes(1))],
    );
    reference
        .graphics_ids_by_path
        .insert("lower-third".to_owned(), 7);
    (yaml, reference)
}

async fn seed(pool: &sqlx::SqlitePool, yaml: &str) {
    pool.execute(r#"INSERT OR IGNORE INTO "Resolution" ("Id", "Name", "Width", "Height") VALUES (1, '1920x1080', 1920, 1080)"#).await.unwrap();
    let repos = make_repositories(pool.clone());
    common::seed_profile_and_channel(&repos, 1).await;
    common::seed_media_graph(pool).await;
    common::seed_media_item(pool, 2, 1).await;
    repos
        .graphics
        .upsert_element(&GraphicsElement {
            id: 7,
            name: "lower-third".to_owned(),
            path: Some("lower-third".to_owned()),
            kind: GraphicsElementKind::Text,
            config: GraphicsElementConfig::Text(TextGraphicsConfig::default()),
            ..GraphicsElement::default()
        })
        .await
        .unwrap();
    sqlx::query(r#"INSERT INTO "Playout" ("Id", "ChannelId", "ScheduleKind", "Seed", "ScheduleFile") VALUES (1, 1, 'Sequential', 42, ?)"#)
        .bind(yaml).execute(pool).await.unwrap();
}

#[tokio::test]
async fn yaml_ambient_state_survives_repeated_database_restarts() {
    let (yaml, reference) = fixture();
    Box::pin(restart_roundtrip(yaml, reference, 4)).await;
}

#[tokio::test]
async fn yaml_nested_filler_survives_repeated_database_restarts() {
    let (yaml, mut reference) = fixture();
    let yaml = yaml.replace(
        "  - key: break\n    items:\n      - content: ident",
        "  - key: break\n    items:\n      - sequence: nested\n        repeat: 2\n        custom_title: Up Next\n  - key: nested\n    items:\n      - content: ident",
    );
    reference.media_by_key.insert(
        "ident".to_owned(),
        [2, 3, 4]
            .map(|id| SchedulingMediaItem::new(id, Duration::minutes(1)))
            .to_vec(),
    );
    Box::pin(restart_roundtrip(yaml, reference, 6)).await;
}

async fn chapter_source(pool: &sqlx::SqlitePool) {
    pool.execute(r#"INSERT INTO "Movie" ("Id") VALUES (1);
        INSERT INTO "MediaVersion" ("Id","MovieId","DateAdded","DateUpdated","Duration","Width","Height","VideoScanKind")
        VALUES (10,1,'2026-04-15','2026-04-15','00:10:00',1280,720,0),
               (11,1,'2026-04-15','2026-04-15','00:10:00',1280,720,0);
        INSERT INTO "MediaChapter" ("MediaVersionId","ChapterId","StartTime","EndTime","Title")
        VALUES (10,3,'00:05:00','00:10:00','Final'), (10,2,'00:02:00','00:05:00','Intermission'),
               (10,1,'00:00:00','00:02:00','Intro'), (11,1,'00:00:00','00:10:00','Other version');"#)
        .await.unwrap();
}

#[tokio::test]
async fn yaml_saved_chapter_expression_uses_only_valid_internal_points() {
    for (expression, warning, parts) in [
        ("point = 120", false, 3),
        ("num = 1 or private_parameter", true, 1),
    ] {
        let pool = common::test_db().await;
        // Two independent keys refer to the same media. Chapters must be
        // projected once and the break itself must not recursively split.
        let yaml = format!(
            r"content:
  - key: main
    media_item: 1
  - key: ident
    media_item: 1
sequence:
  - key: break
    items:
      - content: ident
        count: '1'
playout:
  - mid_roll: true
    sequence: break
    expression: '{expression}'
  - all: main
"
        );
        seed(&pool, &yaml).await;
        chapter_source(&pool).await;
        let repos = make_repositories(pool);
        let playout = repos.playout.get_with_anchor(1).await.unwrap();
        let reference_data = repos
            .scheduling
            .yaml_reference_data(
                1,
                playout.schedule_file.as_deref().unwrap(),
                Duration::zero(),
            )
            .await
            .unwrap();
        assert_eq!(
            reference_data.classic_chapters_by_media_id[&(1, None)].len(),
            3
        );
        let start = common::fixed_time();
        let result = PlayoutBuilder::default()
            .build(SchedulingRequest {
                playout,
                start,
                finish: start + Duration::minutes(20),
                mode: PlayoutBuildMode::Reset,
                reference_data,
            })
            .unwrap();
        assert_eq!(result.added_items.len(), parts);
        assert_eq!(result.warnings.len(), usize::from(warning));
        if warning {
            assert!(!result.warnings[0].contains("private_parameter"));
            assert_eq!(result.added_items[0].out_point, Duration::minutes(10));
        } else {
            assert_eq!(result.added_items[0].out_point, Duration::minutes(2));
            assert_eq!(result.added_items[1].filler_kind, FillerKind::MidRoll);
            assert_eq!(result.added_items[2].in_point, Duration::minutes(2));
            assert_eq!(result.added_history.len(), 2);
        }
    }
}

fn assert_unit(items: &[ersatzrs_domain::PlayoutItem], unit_length: usize) {
    let mid_end = unit_length / 2;
    assert_eq!(items[0].out_point, Duration::minutes(5));
    assert_eq!(items[0].chapter_title.as_deref(), Some("Intermission"));
    assert_eq!(items[mid_end].in_point, Duration::minutes(5));
    assert_eq!(items[mid_end].out_point, Duration::minutes(10));
    for item in [&items[0], &items[mid_end]] {
        assert_eq!(item.preferred_audio_language_code.as_deref(), Some("nld"));
        assert_eq!(item.preferred_audio_title.as_deref(), Some("Original"));
        assert_eq!(
            item.subtitle_mode,
            Some(ersatzrs_domain::ChannelSubtitleMode::Forced)
        );
        assert_eq!(
            item.preferred_subtitle_language_code.as_deref(),
            Some("eng")
        );
    }
    assert!(items[1..mid_end]
        .iter()
        .all(|item| item.filler_kind == FillerKind::MidRoll));
    assert!(items[mid_end + 1..]
        .iter()
        .all(|item| item.filler_kind == FillerKind::PostRoll));
    if unit_length == 6 {
        assert!(items
            .iter()
            .filter(|item| item.filler_kind != FillerKind::None)
            .all(|item| item.custom_title.as_deref() == Some("Up Next")));
    }
    assert!(items
        .iter()
        .filter(|item| item.filler_kind != FillerKind::None)
        .all(|item| item.disable_watermarks));
}

async fn restart_roundtrip(
    yaml: String,
    mut reference: SchedulingReferenceData,
    unit_length: usize,
) {
    let directory = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", directory.path().join("ambient.db").display());
    let pool = ersatzrs_infra::db::init(&url).await.unwrap();
    seed(&pool, &yaml).await;
    chapter_source(&pool).await;
    for id in [3, 4] {
        common::seed_media_item(&pool, id, 1).await;
    }
    let repos = make_repositories(pool.clone());
    let playout = repos.playout.get_with_anchor(1).await.unwrap();
    reference.classic_chapters_by_media_id = repos
        .scheduling
        .yaml_reference_data(1, &yaml, Duration::zero())
        .await
        .unwrap()
        .classic_chapters_by_media_id;
    assert_eq!(reference.classic_chapters_by_media_id[&(1, None)].len(), 3);
    let start = common::fixed_time()
        .with_hour(23)
        .unwrap()
        .with_minute(55)
        .unwrap();
    let oracle = PlayoutBuilder::default()
        .build(SchedulingRequest {
            playout,
            start,
            finish: start + Duration::minutes(35),
            mode: PlayoutBuildMode::Reset,
            reference_data: reference.clone(),
        })
        .unwrap();
    assert_eq!(oracle.added_items.len(), 3 * unit_length);
    drop(repos);
    pool.close().await;
    for build in 0..3 {
        let pool = ersatzrs_infra::db::init(&url).await.unwrap();
        let repos = make_repositories(pool.clone());
        let loaded = repos.playout.get_with_anchor(1).await.unwrap();
        let mut restored = repos
            .scheduling
            .yaml_reference_data(1, &yaml, Duration::zero())
            .await
            .unwrap();
        restored.media_by_key = reference.media_by_key.clone();
        let at = loaded
            .anchor
            .as_ref()
            .map_or(start, |anchor| anchor.next_start);
        let result = PlayoutBuilder::default()
            .build(SchedulingRequest {
                playout: loaded.clone(),
                // Extend the future three times with the same cleanup clock.
                // Advancing it to the tail would expire the first programme
                // before the subsequent Refresh inside its first break.
                start,
                finish: at + Duration::minutes(1),
                mode: if build == 0 {
                    PlayoutBuildMode::Reset
                } else {
                    PlayoutBuildMode::Continue
                },
                reference_data: restored,
            })
            .unwrap();
        assert_eq!(result.clear_items, build == 0);
        assert_eq!(
            result.added_items,
            oracle.added_items[build * unit_length..(build + 1) * unit_length]
        );
        assert_unit(&result.added_items, unit_length);
        repos
            .playout
            .apply_build_result(&result, &loaded, Duration::zero())
            .await
            .unwrap();
        let persisted = repos
            .playout
            .items_in_range(1, at, result.anchor.as_ref().unwrap().next_start)
            .await
            .unwrap();
        assert_eq!(persisted.len(), unit_length);
        assert_persisted_items(&persisted, &result.added_items);
        drop(repos);
        pool.close().await;
    }
    verify_refresh(&url, &yaml, reference, start, unit_length, &oracle).await;
}

async fn verify_refresh(
    url: &str,
    yaml: &str,
    reference: SchedulingReferenceData,
    start: ersatzrs_time::DateTime<Utc>,
    unit_length: usize,
    oracle: &SchedulingResult,
) {
    let pool = ersatzrs_infra::db::init(url).await.unwrap();
    let repos = make_repositories(pool.clone());
    let playout = repos.playout.get_with_anchor(1).await.unwrap();
    let mut restored = repos
        .scheduling
        .yaml_reference_data(1, yaml, Duration::zero())
        .await
        .unwrap();
    restored.media_by_key = reference.media_by_key;
    restored.preservation = ersatzrs_core::scheduling::PlayoutPreservation::KeepCurrent;
    let refresh = PlayoutBuilder::default()
        .build(SchedulingRequest {
            playout: playout.clone(),
            start: start + Duration::seconds(301),
            finish: start + Duration::minutes(35),
            mode: PlayoutBuildMode::Refresh,
            reference_data: restored,
        })
        .unwrap();
    assert_eq!(
        refresh.retain_through,
        Some(oracle.added_items[unit_length - 1].finish)
    );
    assert_eq!(refresh.added_items, oracle.added_items[unit_length..]);
    repos
        .playout
        .apply_build_result(&refresh, &playout, Duration::zero())
        .await
        .unwrap();
    let persisted = repos
        .playout
        .items_in_range(1, start, start + Duration::minutes(45))
        .await
        .unwrap();
    assert_persisted_items(&persisted, &oracle.added_items);
}

#[tokio::test]
async fn yaml_ambient_graphics_lookup_covers_imports_reset_and_named_lists() {
    let pool = common::test_db().await;
    seed(&pool, "{}").await;
    let repos = make_repositories(pool.clone());
    for (id, path) in [(8, "named-off"), (9, "imported")] {
        repos
            .graphics
            .upsert_element(&GraphicsElement {
                id,
                name: path.to_owned(),
                path: Some(path.to_owned()),
                kind: GraphicsElementKind::Text,
                config: GraphicsElementConfig::Text(TextGraphicsConfig::default()),
                ..GraphicsElement::default()
            })
            .await
            .unwrap();
    }
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("import.yaml"),
        "sequence:\n  - key: overlay\n    items:\n      - graphics_on: imported\n",
    )
    .unwrap();
    let yaml = "import: [import.yaml]\nreset:\n  - graphics_on: lower-third\nplayout:\n  - graphics_on: missing\nschedules:\n  - name: Holiday\n    start_date: 12-25\n    end_date: 12-25\n    playout:\n      - graphics_off: named-off\n";
    let schedule = directory.path().join("schedule.yaml");
    std::fs::write(&schedule, yaml).unwrap();
    let loaded = repos
        .scheduling
        .yaml_reference_data(1, schedule.to_str().unwrap(), Duration::zero())
        .await
        .unwrap();
    assert_eq!(
        loaded.graphics_ids_by_path,
        std::collections::BTreeMap::from([
            ("lower-third".to_owned(), 7),
            ("named-off".to_owned(), 8),
            ("imported".to_owned(), 9)
        ])
    );
}

fn assert_persisted_items(
    actual: &[ersatzrs_domain::PlayoutItem],
    expected: &[ersatzrs_domain::PlayoutItem],
) {
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        let mut actual = actual.clone();
        actual.id = expected.id;
        for graphic in &mut actual.graphics_elements {
            graphic.playout_item_id = expected.id;
        }
        assert_eq!(&actual, expected);
    }
}
