use super::*;
use ersatzrs_domain::{FFmpegProfile, GraphicsElement, GraphicsElementConfig, Resolution};

#[tokio::test]
#[ignore = "requires exact packaged FFmpeg and FFprobe 9"]
#[allow(
    clippy::disallowed_methods,
    reason = "manual gate receives the exact packaged executable"
)]
async fn canvas_region_projection_measures_local_image_and_signs_fixed_placement() {
    use tracing::instrument::WithSubscriber as _;

    let root = tempfile::tempdir().unwrap();
    let image = region_image(root.path()).await;
    let (pool, _, channel, _) = super::super::schedule::tests::fixture().await;
    let media = super::super::schedule::bind_media(&pool, super::super::selection::tests::item())
        .await
        .unwrap();
    let profile = playback::PlaybackProfile {
        profile: FFmpegProfile {
            scaling_behavior: ersatzrs_domain::ScalingBehavior::Stretch,
            ..Default::default()
        },
        resolution: Resolution {
            width: 1920,
            height: 1080,
            ..Default::default()
        },
    };
    let mut projected = protocol::PlayoutItem {
        id: "region".into(),
        start: media.item.start,
        finish: media.item.finish,
        source: None,
        tracks: None,
        watermark: None,
        graphics: Vec::new(),
    };
    let mut watermark = plain_watermark_fixture().remove(0);
    watermark.watermark.mode = ChannelWatermarkMode::OpacityExpression;
    watermark.watermark.size = ersatzrs_domain::WatermarkSize::ActualSize;
    watermark.watermark.location = ersatzrs_domain::WatermarkLocation::BottomRight;
    watermark.watermark.horizontal_margin_percent = 0.0;
    watermark.watermark.vertical_margin_percent = 0.0;
    watermark.image = playback::PlaybackWatermarkImage::Local(image);
    let plan = project(
        &pool,
        &channel,
        &media,
        &profile,
        &mut projected,
        &[watermark.clone()],
        &[],
    )
    .with_subscriber(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::WARN)
            .with_ansi(false)
            .with_test_writer()
            .finish(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        plan.binding.region,
        Some(ersatzrs_ffmpeg::CanvasRegion {
            x: 1618,
            y: 928,
            width: 302,
            height: 152
        })
    );
    let relay = MediaRelay::new();
    relay.configure("127.0.0.1:18419".parse().unwrap()).unwrap();
    let published = plan.publish(&relay, None, projected.start).unwrap();
    let value = serde_json::to_value(published).unwrap();
    assert_eq!(
        value["layout"],
        serde_json::json!({"mode":"region", "origin":{"x":1618,"y":928}})
    );
    let stable = serde_json::to_value(&plan).unwrap();
    assert_eq!(stable["hint"]["video"][0]["width"], 302);
    assert_eq!(stable["hint"]["video"][0]["height"], 152);
    for image in [
        playback::PlaybackWatermarkImage::Http("http://127.0.0.1:9/never-probed.png".into()),
        playback::PlaybackWatermarkImage::Local(root.path().join("missing.png")),
    ] {
        watermark.image = image;
        let plan = project(
            &pool,
            &channel,
            &media,
            &profile,
            &mut projected,
            &[watermark.clone()],
            &[],
        )
        .await
        .unwrap()
        .unwrap();
        assert!(plan.binding.region.is_none());
        assert_eq!(plan.hint.video[0].width, 1920);
        assert_eq!(plan.hint.video[0].height, 1080);
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "manual fixture uses the exact packaged executable"
)]
async fn region_image(root: &std::path::Path) -> std::path::PathBuf {
    let image = root.join("region.png");
    let output = tokio::process::Command::new(std::env::var_os("ERSATZRS_FFMPEG").unwrap())
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=301x151,format=rgba",
            "-frames:v",
            "1",
        ])
        .arg(&image)
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    image
}

#[tokio::test]
async fn generated_video_canvas_uses_output_geometry_without_pinning_cover_art() {
    for cover in [false, true] {
        let (pool, _, channel, _) = super::super::schedule::tests::fixture().await;
        sqlx::query(if cover {
            r#"UPDATE "MediaStream" SET "AttachedPic"=1,"Codec"=NULL WHERE "Id"=1"#
        } else {
            r#"DELETE FROM "MediaStream" WHERE "Id"=1"#
        })
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(r#"UPDATE "MediaVersion" SET "SampleAspectRatio"='100:1',"RFrameRate"='1/1' WHERE "Id"=100"#)
            .execute(&pool).await.unwrap();
        let media =
            super::super::schedule::bind_media(&pool, super::super::selection::tests::item())
                .await
                .unwrap();
        let profile = playback::PlaybackProfile {
            profile: FFmpegProfile::default(),
            resolution: Resolution {
                width: 640,
                height: 360,
                ..Default::default()
            },
        };
        let mut projected = super::super::selection::project_item(
            &pool,
            &channel,
            &media.item,
            media.media_version_id,
            protocol::Source::Local {
                path: media.path.clone(),
                in_point_ms: None,
                out_point_ms: None,
                probe_hint: None,
            },
            &profile.resolution,
        )
        .await
        .unwrap();
        let graphics = [ResolvedPlaybackGraphicsElement {
            from_group: false,
            element: GraphicsElement::default(),
            variables: None,
        }];
        let plan = project(
            &pool,
            &channel,
            &media,
            &profile,
            &mut projected,
            &[],
            &graphics,
        )
        .await
        .unwrap()
        .unwrap();
        let value = serde_json::to_value(plan).unwrap();
        assert!(
            value["binding"]["video_stream_index"].is_null(),
            "generated index0 is not an original-media pin"
        );
        assert_eq!(value["hint"]["video"][0]["width"], 640);
        assert_eq!(value["hint"]["video"][0]["height"], 360);
        assert!(
            value["hint"]["video"][0].get("frame_rate").is_none(),
            "cover-art frame rate does not define generated video"
        );
    }
}

#[tokio::test]
async fn copy_profile_omits_watermarks_and_canvas_without_loading_video() {
    let (pool, _, channel, _) = super::super::schedule::tests::fixture().await;
    let media = super::super::schedule::bind_media(&pool, super::super::selection::tests::item())
        .await
        .unwrap();
    let profile = playback::PlaybackProfile {
        profile: FFmpegProfile {
            video_format: FFmpegProfileVideoFormat::Copy,
            ..FFmpegProfile::default()
        },
        resolution: Resolution {
            width: 640,
            height: 360,
            ..Resolution::default()
        },
    };
    let watermarks = plain_watermark_fixture();
    let graphics = [ResolvedPlaybackGraphicsElement {
        from_group: false,
        element: GraphicsElement::default(),
        variables: None,
    }];
    let mut item = protocol::PlayoutItem {
        id: "copy".into(),
        start: media.item.start,
        finish: media.item.finish,
        source: None,
        tracks: None,
        watermark: None,
        graphics: Vec::new(),
    };
    pool.close().await;
    let (fallback_watermarks, fallback_graphics) =
        select_fallback(&pool, &channel, &media.item, &profile)
            .await
            .unwrap();
    assert!(fallback_watermarks.is_empty());
    assert!(fallback_graphics.is_empty());
    for selected in [&[][..], &graphics[..]] {
        assert!(project(
            &pool,
            &channel,
            &media,
            &profile,
            &mut item,
            &watermarks,
            selected
        )
        .await
        .unwrap()
        .is_none());
        assert!(item.graphics.is_empty());
        assert!(item.watermark.is_none());
    }
}

#[tokio::test]
async fn canvas_projection_supports_every_kind_and_issues_scoped_nonprobing_sources() {
    let (pool, _, channel, _) = super::super::schedule::tests::fixture().await;
    let mut media =
        super::super::schedule::bind_media(&pool, super::super::selection::tests::item())
            .await
            .unwrap();
    let profile = playback::PlaybackProfile {
        profile: FFmpegProfile::default(),
        resolution: Resolution {
            width: 640,
            height: 360,
            ..Resolution::default()
        },
    };
    let mut item = protocol::PlayoutItem {
        id: "fixture".into(),
        start: media.item.start,
        finish: media.item.finish,
        source: None,
        tracks: None,
        watermark: None,
        graphics: Vec::new(),
    };
    let relay = MediaRelay::new();
    relay.configure("127.0.0.1:18419".parse().unwrap()).unwrap();
    assert!(
        project(&pool, &channel, &media, &profile, &mut item, &[], &[])
            .await
            .unwrap()
            .is_none()
    );
    for config in [
        GraphicsElementConfig::Image(ersatzrs_domain::ImageGraphicsConfig::default()),
        GraphicsElementConfig::Text(ersatzrs_domain::TextGraphicsConfig::default()),
        GraphicsElementConfig::Script(ersatzrs_domain::ScriptGraphicsConfig::default()),
        GraphicsElementConfig::Motion(ersatzrs_domain::MotionGraphicsConfig::default()),
        GraphicsElementConfig::Subtitle(ersatzrs_domain::SubtitleGraphicsConfig::default()),
    ] {
        let graphics = [ResolvedPlaybackGraphicsElement {
            from_group: false,
            element: GraphicsElement {
                kind: config.kind(),
                config,
                ..GraphicsElement::default()
            },
            variables: None,
        }];
        let plan = project(&pool, &channel, &media, &profile, &mut item, &[], &graphics)
            .await
            .unwrap()
            .unwrap();
        assert_published_plan(&plan, &relay, item.start);
    }
    media.item.id = 0;
    let graphics = [ResolvedPlaybackGraphicsElement {
        from_group: false,
        element: GraphicsElement::default(),
        variables: None,
    }];
    let plan = project(&pool, &channel, &media, &profile, &mut item, &[], &graphics)
        .await
        .unwrap()
        .unwrap();
    assert!(plan.publish(&relay, None, item.start).is_err());
    assert!(plan
        .publish(&relay, Some(uuid::Uuid::new_v4()), item.finish)
        .is_err());
}

fn assert_published_plan(plan: &CanvasProjection, relay: &MediaRelay, start: DateTime<Utc>) {
    let stable = serde_json::to_value(plan).unwrap();
    let first = plan.publish(relay, None, start).unwrap();
    let second = plan.publish(relay, None, start).unwrap();
    assert_eq!(
        serde_json::to_value(&first).unwrap(),
        serde_json::to_value(second).unwrap()
    );
    assert_eq!(first.kind, Some(protocol::GraphicsLayerKind::Canvas));
    let protocol::Source::Http {
        uri,
        headers,
        probe_hint: Some(hint),
        in_point_ms,
        reconnect,
        ..
    } = first.source
    else {
        panic!("finite HTTP canvas with probe hint");
    };
    assert_eq!(in_point_ms, None);
    assert_eq!(reconnect, Some(false));
    assert_eq!(hint.format_name.as_deref(), Some("nut"));
    assert_eq!((hint.video[0].width, hint.video[0].height), (640, 360));
    assert_eq!(hint.video[0].codec, "ffv1");
    assert_eq!(hint.video[0].pix_fmt, "bgra");
    let url = url::Url::parse(&uri).unwrap();
    let binding: CanvasBinding = serde_json::from_str(
        &url.query_pairs()
            .find(|(key, _)| key == "binding")
            .unwrap()
            .1,
    )
    .unwrap();
    let ticket = headers
        .iter()
        .find_map(|header| header.strip_prefix("x-ersatzrs-next-canvas: "))
        .unwrap();
    assert!(relay.authorized_canvas(&binding, ticket, start));
    let instance = uuid::Uuid::new_v4();
    let later = plan
        .publish(relay, Some(instance), start + TimeDelta::seconds(10))
        .unwrap();
    let encoded = serde_json::to_value(later).unwrap();
    let url = url::Url::parse(encoded["source"]["uri"].as_str().unwrap()).unwrap();
    let binding: CanvasBinding = serde_json::from_str(
        &url.query_pairs()
            .find(|(key, _)| key == "binding")
            .unwrap()
            .1,
    )
    .unwrap();
    assert_eq!(binding.session, Some(instance));
    assert_eq!(binding.playout_start, Some(start + TimeDelta::seconds(10)));
    assert_eq!(
        stable,
        serde_json::to_value(plan).unwrap(),
        "issuance must not mutate publication identity"
    );
}

#[tokio::test]
async fn plain_watermarks_bypass_canvas_but_mixed_and_expression_layers_do_not() {
    let (pool, _, channel, _) = super::super::schedule::tests::fixture().await;
    let media = super::super::schedule::bind_media(&pool, super::super::selection::tests::item())
        .await
        .unwrap();
    let profile = playback::PlaybackProfile {
        profile: FFmpegProfile::default(),
        resolution: Resolution {
            width: 640,
            height: 360,
            ..Resolution::default()
        },
    };
    let mut item = protocol::PlayoutItem {
        id: "fixture".into(),
        start: media.item.start,
        finish: media.item.finish,
        source: None,
        tracks: None,
        watermark: None,
        graphics: Vec::new(),
    };
    let mut watermarks = plain_watermark_fixture();
    assert!(project(
        &pool,
        &channel,
        &media,
        &profile,
        &mut item,
        &watermarks,
        &[]
    )
    .await
    .unwrap()
    .is_none());
    assert_eq!(item.graphics.len(), 2);
    assert!(item
        .graphics
        .iter()
        .all(|layer| layer.kind == Some(protocol::GraphicsLayerKind::Media)));
    assert!(matches!(
        item.graphics[0].source,
        protocol::Source::Local { .. }
    ));
    assert_eq!(item.graphics[0].width_percent, None);
    assert!(item.graphics[0].timing.is_none());
    assert!(matches!(
        item.graphics[1].source,
        protocol::Source::Http { .. }
    ));
    assert_eq!(item.graphics[1].width_percent, Some(15.0));
    assert_eq!(item.graphics[1].opacity_percent, Some(80.0));
    assert!(matches!(
        item.graphics[1].timing,
        Some(protocol::WatermarkTiming::Periodic {
            frequency_ms: 300_000,
            hold_ms: 10_000,
            ..
        })
    ));
    let graphics = [ResolvedPlaybackGraphicsElement {
        from_group: false,
        element: GraphicsElement::default(),
        variables: None,
    }];
    assert!(project(
        &pool,
        &channel,
        &media,
        &profile,
        &mut item,
        &watermarks,
        &graphics
    )
    .await
    .unwrap()
    .is_some());
    watermarks[0].watermark.mode = ChannelWatermarkMode::OpacityExpression;
    assert!(project(
        &pool,
        &channel,
        &media,
        &profile,
        &mut item,
        &watermarks,
        &[]
    )
    .await
    .unwrap()
    .is_some());
}

fn plain_watermark_fixture() -> Vec<ResolvedPlaybackWatermark> {
    use crate::playback::PlaybackWatermarkImage;
    use ersatzrs_domain::{ChannelWatermark, WatermarkSize};
    vec![
        ResolvedPlaybackWatermark {
            watermark: ChannelWatermark {
                mode: ChannelWatermarkMode::Intermittent,
                z_index: 2,
                frequency_minutes: 5,
                duration_seconds: 10,
                size: WatermarkSize::Scaled,
                width_percent: 15.0,
                opacity: 80,
                ..Default::default()
            },
            image: PlaybackWatermarkImage::Http("https://example.test/logo.png".into()),
        },
        ResolvedPlaybackWatermark {
            watermark: ChannelWatermark {
                mode: ChannelWatermarkMode::Permanent,
                z_index: 1,
                size: WatermarkSize::ActualSize,
                ..Default::default()
            },
            image: PlaybackWatermarkImage::Local("logo.png".into()),
        },
    ]
}

#[tokio::test]
async fn jukebox_ticker_notice_is_scoped_and_expires_at_its_end() {
    let (pool, _, channel, now) = super::super::schedule::tests::fixture().await;
    sqlx::query("INSERT INTO JukeboxRequest(Id,ChannelId,MediaItemId,SourceId,RequesterId,IdempotencyKey,CreatedAt,UpdatedAt,ExpiresAt,State) VALUES(101,?,10,'test','test','test',?,?,?,'Accepted')")
        .bind(channel.id)
        .bind(now.to_rfc3339()).bind(now.to_rfc3339()).bind((now + TimeDelta::hours(1)).to_rfc3339())
        .execute(&pool).await.unwrap();
    let start = now.timestamp_millis();
    sqlx::query("INSERT INTO JukeboxOnAirRequest(RequestId,ChannelId,CollectionId,Code,StartMs,DurationMs) VALUES(101,?,700,'614',?,5000)")
        .bind(channel.id)
        .bind(start)
        .execute(&pool)
        .await
        .unwrap();
    let code = |channel, collection, at| {
        crate::jukebox_viewer::on_air_code(&pool, channel, collection, at)
    };
    assert_eq!(
        code(channel.id, 700, start + 4999)
            .await
            .unwrap()
            .as_deref(),
        Some("614")
    );
    for (channel, collection, at) in [
        (channel.id, 700, start - 1),
        (channel.id, 700, start + 5000),
        (channel.id, 701, start),
        (channel.id + 1, 700, start),
    ] {
        assert_eq!(code(channel, collection, at).await.unwrap(), None);
    }
}

#[tokio::test]
async fn jukebox_ticker_published_for_native_and_next_only_with_enabled_binding() {
    let (pool, locker, channel, now) = super::super::schedule::tests::fixture().await;
    let items = crate::next_engine::schedule::read_locked(
        &pool,
        &locker,
        &channel,
        now,
        now + TimeDelta::minutes(2),
    )
    .await
    .unwrap()
    .unwrap();
    let mut media = items.items[0].clone();
    let mut profile = playback::PlaybackProfile {
        profile: FFmpegProfile {
            transcode_video: true,
            video_format: FFmpegProfileVideoFormat::H264,
            ..Default::default()
        },
        resolution: Resolution {
            width: 640,
            height: 360,
            ..Default::default()
        },
    };
    let frame = ersatzrs_ffmpeg::FrameSize::new(640, 360);
    let ctx = ticker_context(&channel, &media, frame);
    let dir = tempfile::tempdir().unwrap();
    seed_ticker_editions(&pool).await;
    let native = || playback::render_playback_graphics_overlays(&pool, &[], &ctx, dir.path());
    assert!(native().await.unwrap().overlays.is_empty());
    assert!(ticker_projection(&pool, &channel, &media, &profile)
        .await
        .is_none());
    sqlx::query("INSERT INTO JukeboxViewerBinding(ChannelId,CollectionId,AutomaticApproval) VALUES (?,700,0)")
        .bind(channel.id)
        .execute(&pool)
        .await
        .unwrap();
    let plan = ticker_projection(&pool, &channel, &media, &profile)
        .await
        .unwrap();
    assert_eq!(
        plan.binding.region,
        Some(playback::jukebox_ticker::region(frame))
    );
    let artifacts = native().await.unwrap();
    assert_eq!(artifacts.overlays.len(), 1);
    let script = std::fs::read_to_string(dir.path().join("jukebox-ticker.ass")).unwrap();
    assert!(script.contains("}614  BAND - ON AIR"));
    edit_ticker_and_verify_upgrade(&pool, now).await;
    // A second edition takes over at the exact start of the next Block item.
    let second = &items.items[1];
    let mut late = ctx.clone();
    late.render_time = second.item.start;
    late.playout_item_id = Some(second.item.id);
    let artifacts = playback::render_playback_graphics_overlays(&pool, &[], &late, dir.path())
        .await
        .unwrap();
    assert_eq!(artifacts.overlays.len(), 1);
    let script = std::fs::read_to_string(dir.path().join("jukebox-ticker.ass")).unwrap();
    assert!(script.contains("&H00FF0000"));
    assert!(script.contains("}231  BAND - OTHER VIDEO") && !script.contains("}614  "));
    assert!(ticker_projection(&pool, &channel, second, &profile)
        .await
        .is_some());

    // In a candidate transaction the first item becomes ordinary programming.
    // Its staged projection must agree with that new item even though the
    // committed reader still sees collection 700 on air.
    let mut tx = crate::db::begin_write(&pool).await.unwrap();
    sqlx::query("UPDATE PlayoutItem SET CollectionKey=NULL WHERE Id=1")
        .execute(&mut *tx)
        .await
        .unwrap();
    media.candidate_overlays = Some(
        playback::CandidateOverlayContext::read(&mut tx, media.item.id, now, channel.id, now)
            .await
            .unwrap(),
    );
    tx.rollback().await.unwrap();
    assert!(ticker_projection(&pool, &channel, &media, &profile)
        .await
        .is_none());
    media.candidate_overlays = None;
    assert!(ticker_projection(&pool, &channel, &media, &profile)
        .await
        .is_some());
    profile.profile.video_format = FFmpegProfileVideoFormat::Copy;
    assert!(ticker_projection(&pool, &channel, &media, &profile)
        .await
        .is_none());
    profile.profile.video_format = FFmpegProfileVideoFormat::H264;
    sqlx::query("DELETE FROM AddonInstallation WHERE AddonId='test-viewer'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(native().await.unwrap().overlays.is_empty());
    assert!(ticker_projection(&pool, &channel, &media, &profile)
        .await
        .is_none());
}

async fn edit_ticker_and_verify_upgrade(pool: &DbPool, now: DateTime<Utc>) {
    // A package update or reinstall preserves the edited element, even after a rename.
    use ersatzrs_core::repositories::{GraphicsRenderPreviewRequest, GraphicsRepository};
    let repo = crate::repositories::make_repositories(pool.clone()).graphics;
    let mut element = repo
        .list_elements()
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.name == "Jukebox ticker")
        .unwrap();
    let GraphicsElementConfig::Subtitle(config) = &mut element.config else {
        panic!("expected an editable subtitle element")
    };
    config.template = config
        .template
        .as_ref()
        .map(|t| t.replace("&H0000CCFF", "&H00FF0000"));
    element.name = "Music crawl".into();
    repo.validate_authoring(&GraphicsRenderPreviewRequest {
        element: element.clone(),
        channel_id: None,
        seek_seconds: 0.0,
        render_time: now,
        width: 640,
        height: 360,
        variables: None,
    })
    .await
    .unwrap();
    repo.upsert_element(&element).await.unwrap();
    sqlx::query(
        "UPDATE AddonInstallation SET ManifestJson=ManifestJson WHERE AddonId='test-viewer'",
    )
    .execute(pool)
    .await
    .unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM GraphicsElement WHERE Name IN ('Music crawl','Jukebox ticker')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
}

async fn ticker_projection(
    pool: &DbPool,
    channel: &Channel,
    media: &ScheduledMedia,
    profile: &playback::PlaybackProfile,
) -> Option<Box<CanvasProjection>> {
    let mut projected = protocol::PlayoutItem {
        id: "fixture".into(),
        start: media.item.start,
        finish: media.item.finish,
        source: None,
        tracks: None,
        watermark: None,
        graphics: vec![],
    };
    project(pool, channel, media, profile, &mut projected, &[], &[])
        .await
        .unwrap()
}

async fn seed_ticker_editions(pool: &DbPool) {
    sqlx::raw_sql(r#"UPDATE FFmpegProfile SET TranscodeVideo=1, VideoFormat=1 WHERE Id=1;
        INSERT INTO Collection (Id,Name,UseCustomPlaybackOrder) VALUES (700,'music',0),(701,'late music',0);
        INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt)
        VALUES ('test-viewer','1',1,'digest','digest','{"capabilities":[{"id":"jukebox.viewer.v1"}]}','fixture','2026-01-01','2026-01-01');
        INSERT INTO JukeboxChannel VALUES (1,700);
        UPDATE Playout SET ScheduleKind=2 WHERE Id=1;
        UPDATE PlayoutItem SET CollectionKey='{"CollectionType":0,"CollectionId":700}' WHERE Id=1;
        UPDATE PlayoutItem SET CollectionKey='{"CollectionType":0,"CollectionId":701}' WHERE Id=2"#).execute(pool).await.unwrap();
    for (id, generation, code, title) in [
        (700, "edition-a", "614", "On Air"),
        (701, "edition-b", "231", "Other video"),
    ] {
        let document = serde_json::json!({"generation":generation, "title":"Edition", "prompt":"Request",
            "entries":[{"code":code,"title":title,"artist":"Band","media_item_id":10}]});
        sqlx::query("INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document) VALUES(?,'test-viewer','digest',?,?)")
            .bind(id).bind(generation).bind(document.to_string()).execute(pool).await.unwrap();
    }
}

fn ticker_context(
    channel: &Channel,
    media: &ScheduledMedia,
    frame: ersatzrs_ffmpeg::FrameSize,
) -> playback::PlaybackGraphicsRenderContext {
    let now = media.item.start;
    playback::PlaybackGraphicsRenderContext {
        channel_id: channel.id,
        channel_number: channel.number.clone(),
        render_time: now,
        playout_item_id: Some(media.item.id),
        media: crate::graphics_template::GraphicsMedia::Persisted(media.item.media_item_id),
        media_path: String::new(),
        channel_start_time: now,
        content_start_time: now,
        content_finish_time: None,
        stream_seek_seconds: 0.0,
        duration_seconds: 10.0,
        frame_size: frame,
        square_pixel_frame_size: frame,
        frame_rate: None,
    }
}
