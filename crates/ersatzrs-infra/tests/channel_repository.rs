mod common;

use ersatzrs_core::repositories::{
    ChannelEditorForm, ChannelLogoForm, ChannelNumberUpdate, ChannelRepository,
    FfmpegProfileRepository, PlayoutRepository,
};
use ersatzrs_infra::repositories::make_repositories;
use ersatzrs_time::Duration;
use sqlx::{Executor, Row};

#[tokio::test]
async fn channel_repository_round_trips_and_filters_enabled_channels() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "default"))
        .await
        .unwrap();

    let mut enabled = common::channel(10, "10.1", true);
    enabled.artwork_ids = vec![100, 101];
    let disabled = common::channel(11, "11", false);

    pool.execute(
        r#"INSERT INTO "Artwork" ("Id", "Path", "ArtworkKind", "DateAdded", "DateUpdated") VALUES
         (100, '/art/100.png', 'Poster', '2026-04-15T00:00:00Z', '2026-04-15T00:00:00Z'),
         (101, '/art/101.png', 'Poster', '2026-04-15T00:00:00Z', '2026-04-15T00:00:00Z')"#,
    )
    .await
    .unwrap();

    repos.channel.upsert(&enabled).await.unwrap();
    repos.channel.upsert(&disabled).await.unwrap();

    let loaded = repos.channel.get_with_profile(10).await.unwrap();
    assert_eq!(loaded.number, "10.1");
    assert_eq!(loaded.artwork_ids, vec![100, 101]);

    let by_number = repos.channel.get_by_number("10.1").await.unwrap();
    assert_eq!(by_number.id, 10);

    let enabled_channels = repos.channel.list_enabled().await.unwrap();
    assert_eq!(enabled_channels.len(), 1);
    assert_eq!(enabled_channels[0].id, 10);
    assert!(enabled_channels[0].artwork_ids.is_empty());
}

#[tokio::test]
async fn channel_watch_state_selects_current_playout_and_two_hour_programmes() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "preview"))
        .await
        .unwrap();
    repos
        .channel
        .upsert(&common::channel(10, "10", true))
        .await
        .unwrap();
    common::seed_media_graph(&pool).await;
    pool.execute(r#"INSERT INTO "Movie" ("Id") VALUES (1)"#)
        .await
        .unwrap();
    pool.execute(
        r#"INSERT INTO "MovieMetadata"
           ("Id", "DateAdded", "DateUpdated", "MetadataKind", "MovieId", "Title")
           VALUES (1, '2026-04-15T00:00:00Z', '2026-04-15T00:00:00Z', 0, 1, 'Preview Movie')"#,
    )
    .await
    .unwrap();
    pool.execute(
        r#"INSERT INTO "Playout" ("Id", "ChannelId", "ScheduleKind", "Seed")
           VALUES (19, 10, 'Classic', 0), (20, 10, 'Classic', 0)"#,
    )
    .await
    .unwrap();

    let now = common::fixed_time();
    let mut historical = common::playout_item(29, 19, 1);
    historical.start = now - Duration::hours(2) - Duration::minutes(10);
    historical.finish = now - Duration::hours(2) + Duration::minutes(10);
    repos.playout.upsert_item(&historical).await.unwrap();
    let mut current = common::playout_item(30, 20, 1);
    current.start = now - Duration::minutes(10);
    current.finish = now + Duration::minutes(20);
    repos.playout.upsert_item(&current).await.unwrap();
    let mut next = common::playout_item(31, 20, 1);
    next.start = current.finish;
    next.finish = next.start + Duration::minutes(30);
    next.filler_kind = ersatzrs_domain::FillerKind::PreRoll;
    repos.playout.upsert_item(&next).await.unwrap();
    sqlx::query(
        r#"INSERT INTO "PlayoutGap" ("Id", "PlayoutId", "Start", "Finish")
           VALUES (40, 20, ?, ?)"#,
    )
    .bind(
        (next.finish)
            .naive_utc()
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
    )
    .bind(
        (next.finish + Duration::minutes(10))
            .naive_utc()
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
    )
    .execute(&pool)
    .await
    .unwrap();

    let watch = repos
        .channel
        .get_watch_state(10, now, now - Duration::hours(2), now + Duration::hours(2))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(watch.playout_id, Some(20));
    assert_eq!(watch.ffmpeg_profile_name, "preview");
    assert_eq!(watch.programmes.len(), 3);
    assert_eq!(watch.programmes[0].title, "Preview Movie");
    assert_eq!(watch.programmes[1].filler_kind, 1);
    assert!(watch.programmes[2].is_gap);
}

#[tokio::test]
async fn channel_watch_state_groups_whole_jukebox_windows_only_on_the_selected_playout() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    common::seed_profile_and_channel(&repos, 10).await;
    common::seed_media_graph(&pool).await;
    pool.execute(
        r#"INSERT INTO "Collection" ("Id", "Name", "UseCustomPlaybackOrder", "IsJukebox")
               VALUES (51, 'Requests', 0, 1), (52, 'Regular', 0, 0);
           INSERT INTO "JukeboxChannel" ("ChannelId", "CollectionId") VALUES (10, 51);
           INSERT INTO "Playout" ("Id", "ChannelId", "ScheduleKind", "Seed")
               VALUES (19, 10, 2, 0), (20, 10, 2, 0);
           INSERT INTO "Movie" ("Id") VALUES (1);
           INSERT INTO "MovieMetadata"
               ("Id", "DateAdded", "DateUpdated", "MetadataKind", "MovieId", "Title")
               VALUES (1, '2026-04-15', '2026-04-15', 0, 1, 'Clip')"#,
    )
    .await
    .unwrap();

    let now = common::fixed_time();
    let at = |minutes| now + Duration::minutes(minutes);
    // Same guide group and times on another playout must not affect the current block.
    for (id, playout, start, finish, guide_start, guide_finish, source) in [
        (29, 19, -20, 20, -20, 20, 52),
        (30, 20, -20, -5, -20, 20, 51),
        (31, 20, 0, 20, -20, 20, 51),
        (32, 20, 20, 30, 20, 40, 51),
        (33, 20, 30, 40, 20, 40, 52),
    ] {
        let mut item = common::playout_item(id, playout, 1);
        item.start = at(start);
        item.finish = at(finish);
        item.guide_group = 7;
        item.guide_start = Some(at(guide_start));
        item.guide_finish = Some(at(guide_finish));
        item.collection_key = Some(format!(r#"{{"CollectionType":0,"CollectionId":{source}}}"#));
        repos.playout.upsert_item(&item).await.unwrap();
    }
    pool.execute(
        r#"INSERT INTO "PlayoutGap" ("PlayoutId", "Start", "Finish")
           SELECT 20, a."Finish", b."Start" FROM "PlayoutItem" a, "PlayoutItem" b
           WHERE a."Id"=30 AND b."Id"=31"#,
    )
    .await
    .unwrap();

    // Clip 30 ends at the left edge, and the regular clip 33 starts at the right.
    // Both still determine the grouping. The internal gap stays hidden.
    let watch = repos
        .channel
        .get_watch_state(10, now, at(-5), at(30))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(watch.playout_id, Some(20));
    assert_eq!(watch.programmes.len(), 2);
    let block = &watch.programmes[0];
    assert_eq!((block.id, block.start, block.finish), (30, at(-20), at(20)));
    assert_eq!(block.title, "Channel 10");
    let clip = &watch.programmes[1];
    assert_eq!((clip.id, clip.start, clip.finish), (32, at(20), at(30)));
    assert_eq!(clip.title, "Clip");
}

#[tokio::test]
async fn delayed_mirror_reuses_source_playout_for_admin_watch_and_epg() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "preview"))
        .await
        .unwrap();
    let mut source = common::channel(10, "3", true);
    source.name = "Movie Rewatchables".to_owned();
    source.show_in_epg = true;
    let mut mirror = common::channel(11, "9", true);
    mirror.name = "Movie Rewatchables -1 hour".to_owned();
    mirror.show_in_epg = true;
    mirror.playout_source = ersatzrs_domain::ChannelPlayoutSource::Mirror;
    mirror.mirror_source_channel_id = Some(source.id);
    mirror.playout_offset = Some(Duration::hours(1));
    repos.channel.upsert(&source).await.unwrap();
    repos.channel.upsert(&mirror).await.unwrap();

    common::seed_media_graph(&pool).await;
    pool.execute(r#"INSERT INTO "Movie" ("Id") VALUES (1)"#)
        .await
        .unwrap();
    pool.execute(
        r#"INSERT INTO "MovieMetadata"
           ("Id", "DateAdded", "DateUpdated", "MetadataKind", "MovieId", "Title")
           VALUES (1, '2026-04-15T00:00:00Z', '2026-04-15T00:00:00Z', 0, 1, 'Shared Movie')"#,
    )
    .await
    .unwrap();
    pool.execute(
        r#"INSERT INTO "Playout" ("Id", "ChannelId", "ScheduleKind", "Seed")
           VALUES (20, 10, 'Classic', 0)"#,
    )
    .await
    .unwrap();
    let now = common::fixed_time();
    let mut item = common::playout_item(30, 20, 1);
    item.start = now - Duration::hours(1) - Duration::minutes(10);
    item.finish = now - Duration::hours(1) + Duration::minutes(20);
    repos.playout.upsert_item(&item).await.unwrap();

    let rows = repos.channel.list_admin_rows(false, 0, 50).await.unwrap();
    assert_eq!(
        rows.iter()
            .find(|row| row.id == mirror.id)
            .unwrap()
            .playout_count,
        1
    );

    let watch = repos
        .channel
        .get_watch_state(
            mirror.id,
            now,
            now - Duration::hours(2),
            now + Duration::hours(2),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(watch.playout_id, Some(20));
    assert_eq!(watch.programmes[0].title, "Shared Movie");
    assert_eq!(watch.programmes[0].start, now - Duration::minutes(10));
    assert_eq!(watch.programmes[0].finish, now + Duration::minutes(20));

    let channels = repos
        .channel
        .list_epg_preview_states(now, now - Duration::hours(2), now + Duration::hours(2))
        .await
        .unwrap();
    let source_epg = channels
        .iter()
        .find(|channel| channel.id == source.id)
        .unwrap();
    let mirror_epg = channels
        .iter()
        .find(|channel| channel.id == mirror.id)
        .unwrap();
    assert_eq!(source_epg.playout_id, mirror_epg.playout_id);
    assert_eq!(
        source_epg.programmes[0].title,
        mirror_epg.programmes[0].title
    );
    assert_eq!(
        mirror_epg.programmes[0].start - source_epg.programmes[0].start,
        Duration::hours(1)
    );

    let editor = repos
        .channel
        .get_editor_state(Some(mirror.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(editor.form.playout_offset, Some(Duration::hours(1)));
    assert_eq!(editor.playout_count, 0, "mirror has no independent playout");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn epg_preview_batches_visible_channels_programmes_fillers_and_gaps() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "preview"))
        .await
        .unwrap();

    let mut later = common::channel(10, "10", true);
    later.show_in_epg = true;
    later.sort_number = 10.0;
    let mut first = common::channel(11, "2", true);
    first.show_in_epg = true;
    first.sort_number = 2.0;
    let mut hidden = common::channel(12, "1", true);
    hidden.show_in_epg = false;
    hidden.sort_number = 1.0;
    let mut disabled = common::channel(13, "3", false);
    disabled.show_in_epg = true;
    disabled.sort_number = 3.0;
    for channel in [&later, &first, &hidden, &disabled] {
        repos.channel.upsert(channel).await.unwrap();
    }

    common::seed_media_graph(&pool).await;
    pool.execute(r#"INSERT INTO "Movie" ("Id") VALUES (1)"#)
        .await
        .unwrap();
    pool.execute(
        r#"INSERT INTO "MovieMetadata"
           ("Id", "DateAdded", "DateUpdated", "MetadataKind", "MovieId", "Title")
           VALUES (1, '2026-04-15T00:00:00Z', '2026-04-15T00:00:00Z', 0, 1, 'EPG Movie')"#,
    )
    .await
    .unwrap();
    pool.execute(
        r#"INSERT INTO "Playout" ("Id", "ChannelId", "ScheduleKind", "Seed") VALUES
           (20, 10, 'Classic', 0),
           (21, 11, 'Classic', 0),
           (22, 12, 'Classic', 0),
           (23, 13, 'Classic', 0)"#,
    )
    .await
    .unwrap();

    let now = common::fixed_time();
    for (offset, filler_kind) in (0_i64..=7).zip(0_i32..=7) {
        let mut item = common::playout_item(30 + offset, 21, 1);
        item.start = now - Duration::hours(2) + Duration::minutes(offset * 15);
        item.finish = item.start + Duration::minutes(15);
        item.filler_kind = match filler_kind {
            1 => ersatzrs_domain::FillerKind::PreRoll,
            2 => ersatzrs_domain::FillerKind::MidRoll,
            3 => ersatzrs_domain::FillerKind::PostRoll,
            4 => ersatzrs_domain::FillerKind::Tail,
            5 => ersatzrs_domain::FillerKind::Fallback,
            6 => ersatzrs_domain::FillerKind::GuideMode,
            7 => ersatzrs_domain::FillerKind::DecoDefault,
            _ => ersatzrs_domain::FillerKind::None,
        };
        repos.playout.upsert_item(&item).await.unwrap();
    }
    sqlx::query(
        r#"INSERT INTO "PlayoutGap" ("Id", "PlayoutId", "Start", "Finish")
           VALUES (50, 21, ?, ?)"#,
    )
    .bind(
        (now + Duration::hours(23))
            .naive_utc()
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
    )
    .bind(
        (now + Duration::hours(24))
            .naive_utc()
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
    )
    .execute(&pool)
    .await
    .unwrap();

    let channels = repos
        .channel
        .list_epg_preview_states(now, now - Duration::hours(2), now + Duration::hours(24))
        .await
        .unwrap();

    assert_eq!(
        channels
            .iter()
            .map(|channel| channel.id)
            .collect::<Vec<_>>(),
        [11, 10]
    );
    assert_eq!(channels[0].playout_id, Some(21));
    assert_eq!(channels[0].programmes.len(), 9);
    assert_eq!(
        channels[0]
            .programmes
            .iter()
            .filter(|programme| !programme.is_gap)
            .map(|programme| programme.filler_kind)
            .collect::<Vec<_>>(),
        [0, 1, 2, 3, 4, 5, 99, 100]
    );
    assert_eq!(channels[0].programmes[0].title, "EPG Movie");
    assert!(channels[0].programmes.last().unwrap().is_gap);
    assert_eq!(channels[1].playout_id, Some(20));
    assert!(channels[1].programmes.is_empty());
}

#[tokio::test]
async fn epg_preview_selects_latest_overlapping_item_like_live_playback() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "preview"))
        .await
        .unwrap();
    let mut channel = common::channel(10, "10", true);
    channel.show_in_epg = true;
    repos.channel.upsert(&channel).await.unwrap();
    common::seed_media_graph(&pool).await;
    pool.execute(r#"INSERT INTO "Movie" ("Id") VALUES (1)"#)
        .await
        .unwrap();
    pool.execute(
        r#"INSERT INTO "Playout" ("Id", "ChannelId", "ScheduleKind", "Seed")
           VALUES (20, 10, 'Classic', 0), (21, 10, 'Classic', 0), (22, 10, 'Classic', 0)"#,
    )
    .await
    .unwrap();

    let now = common::fixed_time();
    let mut older = common::playout_item(30, 20, 1);
    older.start = now - Duration::minutes(20);
    older.finish = now + Duration::minutes(30);
    repos.playout.upsert_item(&older).await.unwrap();
    let mut latest = common::playout_item(31, 21, 1);
    latest.start = now - Duration::minutes(5);
    latest.finish = now + Duration::minutes(30);
    repos.playout.upsert_item(&latest).await.unwrap();
    let mut latest_tie_breaker = common::playout_item(32, 22, 1);
    latest_tie_breaker.start = latest.start;
    latest_tie_breaker.finish = latest.finish;
    repos
        .playout
        .upsert_item(&latest_tie_breaker)
        .await
        .unwrap();

    let channels = repos
        .channel
        .list_epg_preview_states(now, now - Duration::hours(2), now + Duration::hours(24))
        .await
        .unwrap();

    assert_eq!(channels.len(), 1);
    assert_eq!(channels[0].playout_id, Some(22));
    assert_eq!(channels[0].programmes[0].id, 32);
}

#[tokio::test]
async fn epg_preview_chunks_title_enrichment_beyond_sqlite_parameter_limit() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "preview"))
        .await
        .unwrap();
    let mut channel = common::channel(10, "10", true);
    channel.show_in_epg = true;
    repos.channel.upsert(&channel).await.unwrap();
    common::seed_media_graph(&pool).await;
    pool.execute(r#"INSERT INTO "Movie" ("Id") VALUES (1)"#)
        .await
        .unwrap();
    pool.execute(
        r#"INSERT INTO "MovieMetadata"
           ("Id", "DateAdded", "DateUpdated", "MetadataKind", "MovieId", "Title")
           VALUES (1, '2026-04-15T00:00:00Z', '2026-04-15T00:00:00Z', 0, 1, 'Batched Movie')"#,
    )
    .await
    .unwrap();
    pool.execute(
        r#"INSERT INTO "Playout" ("Id", "ChannelId", "ScheduleKind", "Seed")
           VALUES (20, 10, 'Classic', 0)"#,
    )
    .await
    .unwrap();
    pool.execute(
        r#"WITH RECURSIVE sequence(n) AS (
               SELECT 0
               UNION ALL
               SELECT n + 1 FROM sequence WHERE n < 1099
           )
           INSERT INTO "PlayoutItem" (
               "Id", "DisableWatermarks", "FillerKind", "Finish", "GuideGroup",
               "InPoint", "MediaItemId", "OutPoint", "PlayoutId", "Start"
           )
           SELECT
               10000 + n, 0, 0,
               datetime('2026-04-15 09:00:00', '+' || (n + 1) || ' minutes'),
               0, '00:00:00', 1, '00:01:00', 20,
               datetime('2026-04-15 09:00:00', '+' || n || ' minutes')
           FROM sequence"#,
    )
    .await
    .unwrap();

    let now = common::fixed_time();
    let channels = repos
        .channel
        .list_epg_preview_states(now, now - Duration::hours(2), now + Duration::hours(24))
        .await
        .unwrap();

    assert_eq!(channels.len(), 1);
    assert_eq!(channels[0].programmes.len(), 1_100);
    assert!(channels[0]
        .programmes
        .iter()
        .all(|programme| programme.title == "Batched Movie"));
}

#[tokio::test]
async fn channel_editor_save_round_trips_full_form_and_logo_artwork() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;

    let result = repos
        .channel
        .save_editor_form(ChannelEditorForm {
            number: "42.1".to_owned(),
            name: "  Full Channel  ".to_owned(),
            group: "  Prime  ".to_owned(),
            categories: Some("Movies,TV".to_owned()),
            ffmpeg_profile_id: 1,
            slug_seconds: Some(2.5),
            logo: ChannelLogoForm {
                path: Some("iptv/logos/custom.png".to_owned()),
                content_type: Some("image/png".to_owned()),
            },
            stream_selector_mode: 1,
            stream_selector: Some("selector.lua".to_owned()),
            preferred_audio_language_code: Some("eng".to_owned()),
            preferred_audio_title: Some("Commentary".to_owned()),
            playout_source: 0,
            playout_mode: 1,
            streaming_mode: 5,
            watermark_id: Some(7),
            fallback_filler_id: Some(9),
            preferred_subtitle_language_code: Some("nld".to_owned()),
            subtitle_mode: 3,
            music_video_credits_mode: 1,
            music_video_credits_template: Some("credits.svg".to_owned()),
            song_video_mode: 1,
            transcode_mode: 0,
            idle_behavior: 1,
            is_enabled: true,
            show_in_epg: true,
            ..ChannelEditorForm::default()
        })
        .await
        .unwrap();

    assert!(result.is_success(), "{:?}", result.validation_errors);
    let id = result.id;

    let state = repos
        .channel
        .get_editor_state(Some(id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(state.form.number, "42.1");
    assert_eq!(state.form.name, "Full Channel");
    assert_eq!(state.form.group, "Prime");
    assert_eq!(state.form.slug_seconds, Some(2.5));
    assert_eq!(
        state.form.logo.path.as_deref(),
        Some("iptv/logos/custom.png")
    );
    assert_eq!(state.form.logo.content_type.as_deref(), Some("image/png"));
    assert_eq!(state.form.watermark_id, Some(7));
    assert_eq!(state.form.fallback_filler_id, Some(9));
    assert_eq!(
        state.form.music_video_credits_template.as_deref(),
        Some("credits.svg")
    );

    let row = sqlx::query(
        r#"SELECT c."SortNumber", c."ShowInEpg", a."Path", a."OriginalContentType"
           FROM "Channel" c
           JOIN "Artwork" a ON a."ChannelId" = c."Id" AND a."ArtworkKind" = 2
           WHERE c."Id" = ?"#,
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let sort_number = row.try_get::<f64, _>("SortNumber").unwrap();
    assert!((sort_number - 42.1).abs() < f64::EPSILON);
    assert_eq!(row.try_get::<i64, _>("ShowInEpg").unwrap(), 1);
    assert_eq!(row.try_get::<String, _>("Path").unwrap(), "custom.png");
    assert_eq!(
        row.try_get::<String, _>("OriginalContentType").unwrap(),
        "image/png"
    );
}

#[tokio::test]
async fn channel_editor_language_options_match_ersatztv_media_codes() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;

    let mut channel = editor_form("43", "Language Seed");
    channel.preferred_audio_language_code = Some("zzx".to_owned());
    let result = repos.channel.save_editor_form(channel).await.unwrap();
    assert!(result.is_success(), "{:?}", result.validation_errors);

    pool.execute(
        r#"INSERT INTO "MediaVersion" (
            "Id", "DateAdded", "DateUpdated", "Duration", "Height", "Width", "VideoScanKind"
           ) VALUES (900, '2026-04-15T00:00:00Z', '2026-04-15T00:00:00Z', '00:01:00', 720, 1280, 0)"#,
    )
    .await
    .unwrap();
    pool.execute(
        r#"INSERT INTO "MediaStream" (
            "Id", "Index", "MediaStreamKind", "Language", "Channels",
            "Default", "Forced", "MediaVersionId"
           ) VALUES (901, 0, 2, 'eng', 2, 1, 0, 900)"#,
    )
    .await
    .unwrap();
    pool.execute(
        r#"INSERT INTO "Subtitle" (
            "Id", "DateAdded", "DateUpdated", "Default", "Forced",
            "Language", "StreamIndex", "SubtitleKind"
           ) VALUES (902, '2026-04-15T00:00:00Z', '2026-04-15T00:00:00Z', 0, 0, 'spa', 2, 0)"#,
    )
    .await
    .unwrap();

    let state = repos
        .channel
        .get_editor_state(Some(result.id))
        .await
        .unwrap()
        .unwrap();
    let language_options = state
        .options
        .language_codes
        .iter()
        .map(|option| {
            (
                option.value.as_deref().unwrap_or_default(),
                option.label.as_str(),
            )
        })
        .collect::<Vec<_>>();

    assert!(language_options.contains(&("eng", "English")));
    assert!(language_options.contains(&("spa", "Spanish")));
    assert!(language_options.contains(&("zzx", "zzx")));
}

#[tokio::test]
async fn channel_editor_lists_bundled_music_video_credit_templates() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;

    let state = repos.channel.get_editor_state(None).await.unwrap().unwrap();

    assert_eq!(
        state.options.music_video_credit_templates,
        vec![
            "_ArtistTitleAlbum_CenterTop".to_owned(),
            "_ArtistTitle_LeftMiddle".to_owned(),
            "_MusicFactory_ArtistTitle".to_owned(),
            "_default.ass".to_owned(),
        ]
    );
}

#[tokio::test]
async fn channel_editor_new_channel_defaults_to_next_and_ersatzrs_group() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;

    let state = repos.channel.get_editor_state(None).await.unwrap().unwrap();
    assert_eq!(state.form.group, "ErsatzRS");
    assert_eq!(state.form.name, "New Channel");
    assert_eq!(state.form.streaming_engine, 1);
    assert_eq!(state.form.streaming_mode, 5);

    let mut form = state.form.clone();
    form.number = "77".to_owned();
    let result = repos.channel.save_editor_form(form).await.unwrap();
    assert!(result.is_success(), "{:?}", result.validation_errors);

    let saved = repos
        .channel
        .get_editor_state(Some(result.id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.form.group, "ErsatzRS");
    assert_eq!(saved.form.streaming_engine, 1);
    assert_eq!(saved.form.streaming_mode, 5);
    assert_eq!(saved.form.xmltv_block_names, Some(false));
    let mut edit = saved.form;
    for option in [Some(true), None, Some(false)] {
        edit.xmltv_block_names = option;
        let result = repos.channel.save_editor_form(edit.clone()).await.unwrap();
        assert!(result.is_success());
        let reopened = repos
            .channel
            .get_editor_state(Some(result.id))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            reopened.form.xmltv_block_names,
            Some(option.unwrap_or(true))
        );
    }
}

#[tokio::test]
async fn channel_editor_save_validates_parity_rules() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;

    let result = repos
        .channel
        .save_editor_form(editor_form("50", "Existing"))
        .await
        .unwrap();
    assert!(result.is_success(), "{:?}", result.validation_errors);

    let duplicate = repos
        .channel
        .save_editor_form(editor_form("50", "Duplicate"))
        .await
        .unwrap();
    assert_has_error(&duplicate.validation_errors, "number");

    let mut missing = editor_form("50.1", "Missing");
    missing.id = 9999;
    let missing = repos.channel.save_editor_form(missing).await.unwrap();
    assert_has_error(&missing.validation_errors, "id");

    let mut invalid = editor_form("51", "Invalid");
    invalid.is_enabled = false;
    invalid.show_in_epg = true;
    invalid.fallback_filler_id = Some(10);
    invalid.external_logo_url = Some("ftp://example.invalid/logo.png".to_owned());
    let invalid = repos.channel.save_editor_form(invalid).await.unwrap();
    assert_has_error(&invalid.validation_errors, "show_in_epg");
    assert_has_error(&invalid.validation_errors, "fallback_filler_id");
    assert_has_error(&invalid.validation_errors, "external_logo_url");

    let mut localhost_logo = editor_form("51.1", "Localhost Logo");
    localhost_logo.external_logo_url = Some("http://localhost/logo.png".to_owned());
    let localhost_logo = repos
        .channel
        .save_editor_form(localhost_logo)
        .await
        .unwrap();
    assert!(
        localhost_logo.is_success(),
        "{:?}",
        localhost_logo.validation_errors
    );

    let mut mirror = editor_form("52", "Mirror");
    mirror.playout_source = 1;
    mirror.mirror_source_channel_id = Some(result.id);
    mirror.playout_offset = Some(Duration::hours(13));
    let mirror = repos.channel.save_editor_form(mirror).await.unwrap();
    assert_has_error(&mirror.validation_errors, "playout_offset");
}

#[tokio::test]
async fn channel_number_editor_lists_and_swaps_numbers_atomically() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;

    let first_id = repos
        .channel
        .save_editor_form(editor_form("1", "First"))
        .await
        .unwrap()
        .id;
    let second_id = repos
        .channel
        .save_editor_form(editor_form("2", "Second"))
        .await
        .unwrap()
        .id;
    let tenth_id = repos
        .channel
        .save_editor_form(editor_form("10", "Tenth"))
        .await
        .unwrap()
        .id;

    let rows = repos.channel.list_number_rows().await.unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| (row.id, row.number.as_str(), row.name.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (first_id, "1", "First"),
            (second_id, "2", "Second"),
            (tenth_id, "10", "Tenth"),
        ]
    );

    let result = repos
        .channel
        .save_number_updates(vec![
            ChannelNumberUpdate {
                id: first_id,
                number: "2".to_owned(),
            },
            ChannelNumberUpdate {
                id: second_id,
                number: "1".to_owned(),
            },
            ChannelNumberUpdate {
                id: tenth_id,
                number: "10".to_owned(),
            },
        ])
        .await
        .unwrap();
    assert!(result.is_success(), "{:?}", result.validation_errors);
    assert_eq!(result.changed_ids, vec![first_id, second_id]);

    let rows = repos.channel.list_number_rows().await.unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| (row.id, row.number.as_str()))
            .collect::<Vec<_>>(),
        vec![(second_id, "1"), (first_id, "2"), (tenth_id, "10")]
    );

    let saved = sqlx::query(
        r#"SELECT "Id", "Number", "SortNumber"
           FROM "Channel"
           WHERE "Id" IN (?, ?)
           ORDER BY "Id""#,
    )
    .bind(first_id)
    .bind(second_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(saved[0].try_get::<String, _>("Number").unwrap(), "2");
    assert!((saved[0].try_get::<f64, _>("SortNumber").unwrap() - 2.0).abs() < f64::EPSILON);
    assert_eq!(saved[1].try_get::<String, _>("Number").unwrap(), "1");
    assert!((saved[1].try_get::<f64, _>("SortNumber").unwrap() - 1.0).abs() < f64::EPSILON);
}

#[tokio::test]
async fn channel_number_editor_rejects_invalid_and_duplicate_numbers() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;

    let first_id = repos
        .channel
        .save_editor_form(editor_form("3", "First"))
        .await
        .unwrap()
        .id;
    let second_id = repos
        .channel
        .save_editor_form(editor_form("4", "Second"))
        .await
        .unwrap()
        .id;

    let invalid = repos
        .channel
        .save_number_updates(vec![
            ChannelNumberUpdate {
                id: first_id,
                number: "abc".to_owned(),
            },
            ChannelNumberUpdate {
                id: second_id,
                number: "4".to_owned(),
            },
        ])
        .await
        .unwrap();
    assert_has_error(&invalid.validation_errors, &format!("number_{first_id}"));

    let duplicate = repos
        .channel
        .save_number_updates(vec![
            ChannelNumberUpdate {
                id: first_id,
                number: "5".to_owned(),
            },
            ChannelNumberUpdate {
                id: second_id,
                number: "5".to_owned(),
            },
        ])
        .await
        .unwrap();
    assert_has_error(&duplicate.validation_errors, &format!("number_{second_id}"));

    let rows = repos.channel.list_number_rows().await.unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row.number.as_str())
            .collect::<Vec<_>>(),
        vec!["3", "4"]
    );
}

#[tokio::test]
async fn generated_channel_save_discards_submitted_mirror_options() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;

    let source_id = repos
        .channel
        .save_editor_form(editor_form("53", "Source"))
        .await
        .unwrap()
        .id;

    let mut generated = editor_form("54", "Generated");
    generated.playout_source = 0;
    generated.mirror_source_channel_id = Some(source_id);
    generated.playout_offset = Some(Duration::hours(4));
    let result = repos.channel.save_editor_form(generated).await.unwrap();
    assert!(result.is_success(), "{:?}", result.validation_errors);

    let row = sqlx::query(
        r#"SELECT "MirrorSourceChannelId", "PlayoutOffset"
           FROM "Channel"
           WHERE "Id" = ?"#,
    )
    .bind(result.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row.try_get::<Option<i64>, _>("MirrorSourceChannelId")
            .unwrap(),
        None
    );
    assert_eq!(
        row.try_get::<Option<String>, _>("PlayoutOffset").unwrap(),
        None
    );
}

#[tokio::test]
async fn channel_editor_save_replaces_logo_and_preserves_generated_source_with_playouts() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;

    let mut source_form = editor_form("60", "Source");
    source_form.playout_source = 0;
    let source_id = repos
        .channel
        .save_editor_form(source_form)
        .await
        .unwrap()
        .id;

    let mut target_form = editor_form("61", "Target");
    target_form.logo = ChannelLogoForm {
        path: Some("iptv/logos/original.png".to_owned()),
        content_type: Some("image/png".to_owned()),
    };
    let target_id = repos
        .channel
        .save_editor_form(target_form)
        .await
        .unwrap()
        .id;

    sqlx::query(
        r#"INSERT INTO "Playout" ("Id", "ChannelId", "ScheduleKind", "Seed")
           VALUES (600, ?, 0, 1)"#,
    )
    .bind(target_id)
    .execute(&pool)
    .await
    .unwrap();

    let mut update = editor_form("61", "Target Updated");
    update.id = target_id;
    update.playout_source = 1;
    update.mirror_source_channel_id = Some(source_id);
    update.playout_offset = Some(Duration::hours(-1));
    update.external_logo_url = Some("https://example.com/logo.png".to_owned());
    update.logo = ChannelLogoForm::default();
    let update = repos.channel.save_editor_form(update).await.unwrap();
    assert!(update.is_success(), "{:?}", update.validation_errors);

    let row = sqlx::query(
        r#"SELECT c."PlayoutSource", c."MirrorSourceChannelId", c."PlayoutOffset",
                  a."Path", a."OriginalContentType"
           FROM "Channel" c
           JOIN "Artwork" a ON a."ChannelId" = c."Id" AND a."ArtworkKind" = 2
           WHERE c."Id" = ?"#,
    )
    .bind(target_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(row.try_get::<i64, _>("PlayoutSource").unwrap(), 0);
    assert_eq!(
        row.try_get::<Option<i64>, _>("MirrorSourceChannelId")
            .unwrap(),
        None
    );
    assert_eq!(
        row.try_get::<Option<String>, _>("PlayoutOffset").unwrap(),
        None
    );
    assert_eq!(
        row.try_get::<String, _>("Path").unwrap(),
        "https://example.com/logo.png"
    );
    assert_eq!(
        row.try_get::<Option<String>, _>("OriginalContentType")
            .unwrap(),
        None
    );

    let artwork_count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM "Artwork" WHERE "ChannelId" = ? AND "ArtworkKind" = 2"#,
    )
    .bind(target_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(artwork_count, 1);
}

fn editor_form(number: &str, name: &str) -> ChannelEditorForm {
    ChannelEditorForm {
        number: number.to_owned(),
        name: name.to_owned(),
        group: "ErsatzTV".to_owned(),
        ffmpeg_profile_id: 1,
        streaming_mode: 5,
        playout_source: 0,
        playout_mode: 0,
        stream_selector_mode: 0,
        music_video_credits_mode: 0,
        song_video_mode: 0,
        transcode_mode: 0,
        idle_behavior: 0,
        is_enabled: true,
        show_in_epg: true,
        ..ChannelEditorForm::default()
    }
}

async fn seed_editor_dependencies(
    pool: &sqlx::SqlitePool,
    repos: &ersatzrs_infra::repositories::Repositories,
) {
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "default"))
        .await
        .unwrap();

    pool.execute(
        r#"INSERT INTO "ChannelWatermark" (
            "Id", "Name", "DurationSeconds", "FrequencyMinutes",
            "HorizontalMarginPercent", "ImageSource", "Location", "Mode",
            "Opacity", "PlaceWithinSourceContent", "Size",
            "VerticalMarginPercent", "WidthPercent", "ZIndex"
           ) VALUES (7, 'Bug', 0, 0, 0, 0, 0, 0, 100, 0, 0, 0, 10, 0)"#,
    )
    .await
    .unwrap();

    pool.execute(
        r#"INSERT INTO "FillerPreset" (
            "Id", "Name", "AllowWatermarks", "CollectionType", "FillerKind",
            "FillerMode", "UseChaptersAsMediaItems"
           ) VALUES
           (9, 'Fallback', 1, 0, 5, 0, 0),
           (10, 'Non Fallback', 1, 0, 1, 0, 0)"#,
    )
    .await
    .unwrap();
}

fn assert_has_error(errors: &[ersatzrs_core::repositories::ChannelValidationError], field: &str) {
    assert!(
        errors.iter().any(|error| error.field == field),
        "expected validation error for {field}, got {errors:?}"
    );
}

#[tokio::test]
async fn channel_streaming_engine_editor_round_trip_normalizes_next_on_create_and_update() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;
    for mode in [4, 1, 2] {
        let mut candidate = editor_form(&format!("9{mode}"), "Next mode creation");
        candidate.streaming_engine = 1;
        candidate.streaming_mode = mode;
        let saved = repos.channel.save_editor_form(candidate).await.unwrap();
        assert!(saved.validation_errors.is_empty());
        let created = repos
            .channel
            .get_editor_state(Some(saved.id))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(created.form.streaming_mode, 4);
    }
    let mut form = editor_form("81", "Engine selection");
    form.streaming_engine = 1;
    form.streaming_mode = 5;
    form.preferred_audio_language_code = Some("nl".to_owned());
    form.preferred_subtitle_language_code = Some("en".to_owned());
    let saved = repos.channel.save_editor_form(form).await.unwrap();
    assert!(saved.validation_errors.is_empty());
    let id = saved.id;
    let loaded = repos.channel.get_with_profile(id).await.unwrap();
    assert_eq!(
        loaded.streaming_engine,
        ersatzrs_domain::StreamingEngine::Next
    );
    assert_eq!(
        loaded.streaming_mode,
        ersatzrs_domain::StreamingMode::TransportStreamHybrid
    );
    let mut form = repos
        .channel
        .get_editor_state(Some(id))
        .await
        .unwrap()
        .unwrap()
        .form;
    assert_eq!(form.streaming_engine, 1);
    assert_eq!(form.streaming_mode, 5);
    assert_eq!(form.preferred_audio_language_code.as_deref(), Some("nl"));
    assert_eq!(form.preferred_subtitle_language_code.as_deref(), Some("en"));
    for mode in [4, 5, 1, 2] {
        form.streaming_mode = mode;
        let saved = repos.channel.save_editor_form(form).await.unwrap();
        assert!(saved.validation_errors.is_empty());
        form = repos
            .channel
            .get_editor_state(Some(id))
            .await
            .unwrap()
            .unwrap()
            .form;
        assert_eq!(
            form.streaming_mode,
            if matches!(mode, 4 | 5) { mode } else { 4 },
            "Next must preserve supported modes on update"
        );
    }
    form.streaming_engine = 0;
    form.streaming_mode = 5;
    let saved = repos.channel.save_editor_form(form).await.unwrap();
    assert!(saved.validation_errors.is_empty());
    let loaded = repos.channel.get_with_profile(id).await.unwrap();
    assert_eq!(
        loaded.streaming_engine,
        ersatzrs_domain::StreamingEngine::Legacy
    );
    assert_eq!(
        loaded.streaming_mode,
        ersatzrs_domain::StreamingMode::TransportStreamHybrid
    );
    let mut loaded = loaded;
    loaded.streaming_engine = ersatzrs_domain::StreamingEngine::Next;
    loaded.streaming_mode = ersatzrs_domain::StreamingMode::HttpLiveStreamingSegmenter;
    repos.channel.upsert(&loaded).await.unwrap();
    assert_eq!(
        repos
            .channel
            .get_by_number("81")
            .await
            .unwrap()
            .streaming_engine,
        ersatzrs_domain::StreamingEngine::Next
    );
}

#[tokio::test]
async fn channel_streaming_engine_editor_rejects_unknown_engine_without_creating_channel() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;
    let mut form = editor_form("82", "Invalid engine");
    form.streaming_engine = 99;
    let result = repos.channel.save_editor_form(form).await.unwrap();
    assert_has_error(&result.validation_errors, "streaming_engine");
    assert!(repos.channel.get_by_number("82").await.is_err());
}

#[tokio::test]
async fn channel_next_engine_text_subtitle_mode_round_trips_all_write_paths() {
    use ersatzrs_domain::NextEngineTextSubtitleMode;
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;
    let mut form = editor_form("83", "Text subtitle choice");
    assert_eq!(form.next_engine_text_subtitle_mode, 0);
    form.streaming_engine = 1;
    form.next_engine_text_subtitle_mode = 1;
    let saved = repos.channel.save_editor_form(form).await.unwrap();
    assert!(saved.validation_errors.is_empty());
    let mut loaded = repos.channel.get_with_profile(saved.id).await.unwrap();
    assert_eq!(
        loaded.next_engine_text_subtitle_mode,
        NextEngineTextSubtitleMode::Convert
    );
    let mut form = repos
        .channel
        .get_editor_state(Some(saved.id))
        .await
        .unwrap()
        .unwrap()
        .form;
    assert_eq!(form.next_engine_text_subtitle_mode, 1);
    // Changing engines must retain the saved Next preference.
    form.streaming_engine = 0;
    let updated = repos.channel.save_editor_form(form).await.unwrap();
    assert!(updated.validation_errors.is_empty());
    loaded = repos.channel.get_with_profile(saved.id).await.unwrap();
    assert_eq!(
        loaded.next_engine_text_subtitle_mode,
        NextEngineTextSubtitleMode::Convert
    );
    loaded.next_engine_text_subtitle_mode = NextEngineTextSubtitleMode::Burn;
    repos.channel.upsert(&loaded).await.unwrap();
    assert_eq!(
        repos
            .channel
            .get_with_profile(saved.id)
            .await
            .unwrap()
            .next_engine_text_subtitle_mode,
        NextEngineTextSubtitleMode::Burn
    );
    let mut form = repos
        .channel
        .get_editor_state(Some(saved.id))
        .await
        .unwrap()
        .unwrap()
        .form;
    form.next_engine_text_subtitle_mode = 1;
    assert!(repos
        .channel
        .save_editor_form(form)
        .await
        .unwrap()
        .validation_errors
        .is_empty());
    assert_eq!(
        repos
            .channel
            .get_with_profile(saved.id)
            .await
            .unwrap()
            .next_engine_text_subtitle_mode,
        NextEngineTextSubtitleMode::Convert
    );
}

#[tokio::test]
async fn channel_next_engine_text_subtitle_mode_rejects_invalid_editor_values() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    seed_editor_dependencies(&pool, &repos).await;
    for mode in [-1, 2] {
        let mut form = editor_form("84", "Invalid text subtitle choice");
        form.next_engine_text_subtitle_mode = mode;
        let result = repos.channel.save_editor_form(form).await.unwrap();
        assert_has_error(&result.validation_errors, "next_engine_text_subtitle_mode");
        assert!(repos.channel.get_by_number("84").await.is_err());
    }
}

#[tokio::test]
async fn troubleshooting_channel_round_trips_all_persisted_streaming_modes() {
    use ersatzrs_core::repositories::TroubleshootingRepository as _;
    use ersatzrs_domain::StreamingMode;

    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "preview"))
        .await
        .unwrap();
    for (stored, mode) in [
        (1, StreamingMode::TransportStream),
        (2, StreamingMode::HttpLiveStreamingDirect),
        (4, StreamingMode::HttpLiveStreamingSegmenter),
        (5, StreamingMode::TransportStreamHybrid),
    ] {
        let mut channel = common::channel(10, "10", true);
        channel.streaming_mode = mode;
        repos.channel.upsert(&channel).await.unwrap();
        let persisted: i32 =
            sqlx::query_scalar(r#"SELECT "StreamingMode" FROM "Channel" WHERE "Id" = 10"#)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(persisted, stored);
        let live = repos.channel.get_by_number("10").await.unwrap();
        let preview = repos
            .troubleshooting
            .load_preview_channel_admin(10)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(live.streaming_mode, mode);
        assert_eq!(preview.streaming_mode, live.streaming_mode);
    }
    for invalid in [0, 3, 99] {
        sqlx::query(r#"UPDATE "Channel" SET "StreamingMode" = ? WHERE "Id" = 10"#)
            .bind(invalid)
            .execute(&pool)
            .await
            .unwrap();
        assert!(repos.channel.get_by_number("10").await.is_err());
        assert!(repos
            .troubleshooting
            .load_preview_channel_admin(10)
            .await
            .is_err());
    }
}

#[tokio::test]
async fn playback_troubleshooting_projection_retains_each_owning_channel_engine() {
    use ersatzrs_core::repositories::TroubleshootingRepository;
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "default"))
        .await
        .unwrap();
    let repository = ersatzrs_infra::repositories::SqliteTroubleshootingRepository(pool);
    for (id, engine) in [
        (10, ersatzrs_domain::StreamingEngine::Legacy),
        (11, ersatzrs_domain::StreamingEngine::Next),
    ] {
        let mut channel = common::channel(id, &id.to_string(), true);
        channel.streaming_engine = engine;
        channel.preferred_audio_language_code = Some("nld".to_owned());
        channel.preferred_subtitle_language_code = Some("eng".to_owned());
        repos.channel.upsert(&channel).await.unwrap();
        let context = repository.load_playback_context_admin(0, id).await.unwrap();
        assert_eq!(context.channel.unwrap().streaming_engine, engine);
        let stored = repos.channel.get_with_profile(id).await.unwrap();
        assert_eq!(stored.streaming_engine, engine);
        assert_eq!(stored.preferred_audio_language_code.as_deref(), Some("nld"));
        assert_eq!(
            stored.preferred_subtitle_language_code.as_deref(),
            Some("eng")
        );
    }
}

#[tokio::test]
async fn source_teletext_delivery_is_explicit_preserved_and_output_channel_local() {
    use ersatzrs_domain::SourceTeletextCaptionDelivery::{Burn, DvbSubtitles};
    use ersatzrs_infra::source_teletext_delivery::load_channel_source_teletext_delivery as load;
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "default"))
        .await
        .unwrap();
    let saved = repos
        .channel
        .save_editor_form(editor_form("81", "Source"))
        .await
        .unwrap();
    assert!(saved.is_success());
    assert_eq!(load(&pool, saved.id).await.unwrap(), Burn);
    let mut form = repos
        .channel
        .get_editor_state(Some(saved.id))
        .await
        .unwrap()
        .unwrap()
        .form;
    assert_eq!(form.source_teletext_delivery, Some(0));
    form.teletext_enabled = Some(true);
    form.source_teletext_delivery = Some(1);
    assert!(repos
        .channel
        .save_editor_form(form.clone())
        .await
        .unwrap()
        .is_success());
    assert_eq!(load(&pool, saved.id).await.unwrap(), DvbSubtitles);
    form.teletext_enabled = None; // Older editors omit both teletext choices.
    form.source_teletext_delivery = None;
    form.name = "Preserved choice".into();
    assert!(repos
        .channel
        .save_editor_form(form.clone())
        .await
        .unwrap()
        .is_success());
    assert_eq!(load(&pool, saved.id).await.unwrap(), DvbSubtitles);
    assert!(repos.channel.teletext_enabled(saved.id).await.unwrap());
    let mirror = repos
        .channel
        .save_editor_form(ChannelEditorForm {
            playout_source: 1,
            mirror_source_channel_id: Some(saved.id),
            ..editor_form("82", "Mirror")
        })
        .await
        .unwrap();
    assert!(mirror.is_success(), "{:?}", mirror.validation_errors);
    assert_eq!(load(&pool, mirror.id).await.unwrap(), Burn);
    let mut mirror_form = repos
        .channel
        .get_editor_state(Some(mirror.id))
        .await
        .unwrap()
        .unwrap()
        .form;
    mirror_form.source_teletext_delivery = Some(1);
    assert!(repos
        .channel
        .save_editor_form(mirror_form)
        .await
        .unwrap()
        .is_success());
    form.teletext_enabled = Some(false);
    form.source_teletext_delivery = Some(0);
    assert!(repos
        .channel
        .save_editor_form(form)
        .await
        .unwrap()
        .is_success());
    assert_eq!(load(&pool, saved.id).await.unwrap(), Burn);
    assert_eq!(load(&pool, mirror.id).await.unwrap(), DvbSubtitles);
    assert!(!repos.channel.teletext_enabled(saved.id).await.unwrap());
    assert!(!repos.channel.teletext_enabled(mirror.id).await.unwrap());
}

#[tokio::test]
async fn source_teletext_delivery_rejects_invalid_and_incompatible_saves_atomically() {
    use ersatzrs_domain::channel_source_teletext_delivery_key;
    use ersatzrs_infra::source_teletext_delivery::load_channel_source_teletext_delivery as load;
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "default"))
        .await
        .unwrap();
    let saved = repos
        .channel
        .save_editor_form(ChannelEditorForm {
            source_teletext_delivery: Some(1),
            ..editor_form("83", "Unchanged")
        })
        .await
        .unwrap();
    assert!(saved.is_success());
    let original = repos
        .channel
        .get_editor_state(Some(saved.id))
        .await
        .unwrap()
        .unwrap()
        .form;
    for (delivery, engine, mode) in [
        (Some(2), 0, 5),
        (Some(1), 1, 5),
        (None, 1, 5),
        (Some(1), 0, 4),
        (None, 0, 2),
    ] {
        let result = repos
            .channel
            .save_editor_form(ChannelEditorForm {
                source_teletext_delivery: delivery,
                streaming_engine: engine,
                streaming_mode: mode,
                name: "Must not persist".into(),
                ..original.clone()
            })
            .await
            .unwrap();
        assert!(!result.is_success());
        assert!(result
            .validation_errors
            .iter()
            .any(|error| error.field == "source_teletext_delivery"));
        assert_eq!(
            repos
                .channel
                .get_editor_state(Some(saved.id))
                .await
                .unwrap()
                .unwrap()
                .form,
            original
        );
    }
    let channel = repos.channel.get_with_profile(saved.id).await.unwrap();
    let key = channel_source_teletext_delivery_key(&channel.unique_id);
    sqlx::query(r#"UPDATE "ConfigElement" SET "Value" = 'bad' WHERE "Key" = ?"#)
        .bind(&key)
        .execute(&pool)
        .await
        .unwrap();
    assert!(load(&pool, saved.id).await.is_err());
    assert!(repos
        .channel
        .get_editor_state(Some(saved.id))
        .await
        .is_err());
    assert!(repos
        .channel
        .save_editor_form(ChannelEditorForm {
            source_teletext_delivery: None,
            name: "Must not persist".into(),
            ..original.clone()
        })
        .await
        .is_err());
    assert_eq!(
        repos.channel.get_with_profile(saved.id).await.unwrap().name,
        "Unchanged"
    );
    assert_delivery_storage_representations(&pool, saved.id, &key).await;
}

async fn assert_delivery_storage_representations(
    pool: &sqlx::SqlitePool,
    channel_id: i64,
    key: &str,
) {
    use ersatzrs_infra::source_teletext_delivery::load_channel_source_teletext_delivery as load;
    for invalid in [
        r#"UPDATE "ConfigElement" SET "Value" = NULL WHERE "Key" = ?"#,
        r#"UPDATE "ConfigElement" SET "Value" = x'FF' WHERE "Key" = ?"#,
    ] {
        sqlx::query(invalid).bind(key).execute(pool).await.unwrap();
        assert!(load(pool, channel_id).await.is_err());
    }
    sqlx::query(r#"UPDATE "ConfigElement" SET "Value" = x'31' WHERE "Key" = ?"#)
        .bind(key)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(
        load(pool, channel_id).await.unwrap(),
        ersatzrs_domain::SourceTeletextCaptionDelivery::DvbSubtitles
    );
}

#[tokio::test]
async fn source_teletext_delivery_delete_does_not_leak_to_reused_channel_ids() {
    use ersatzrs_domain::{channel_source_teletext_delivery_key, SourceTeletextCaptionDelivery};
    use ersatzrs_infra::source_teletext_delivery::load_channel_source_teletext_delivery as load;
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    repos
        .ffmpeg_profile
        .upsert(&common::profile(1, "default"))
        .await
        .unwrap();
    let saved = repos
        .channel
        .save_editor_form(ChannelEditorForm {
            source_teletext_delivery: Some(1),
            ..editor_form("84", "Deleted")
        })
        .await
        .unwrap();
    assert!(saved.is_success());
    let old = repos.channel.get_with_profile(saved.id).await.unwrap();
    let key = channel_source_teletext_delivery_key(&old.unique_id);
    sqlx::query(r#"INSERT INTO "ConfigElement" ("Key", "Value") VALUES ('synthetic.unrelated', 'preserve')"#)
        .execute(&pool).await.unwrap();
    repos.channel.delete(saved.id).await.unwrap();
    assert!(load(&pool, saved.id).await.is_err());
    let count: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "ConfigElement" WHERE "Key" = ?"#)
        .bind(&key)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    let fresh = common::channel(saved.id, "85", true);
    assert_ne!(fresh.unique_id, old.unique_id);
    repos.channel.upsert(&fresh).await.unwrap();
    assert_eq!(
        load(&pool, fresh.id).await.unwrap(),
        SourceTeletextCaptionDelivery::Burn
    );
    let unrelated: String = sqlx::query_scalar(
        r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = 'synthetic.unrelated'"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unrelated, "preserve");
}
