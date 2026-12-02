//! Managed jukebox and TV-guide packages compose on one channel and share the
//! publication freshness check. The parent fixture runs the installed commands.
use super::*;
use ersatzrs_infra::{addons::list_local_addon_sources, jukebox_viewer};

#[path = "jukebox_atlas.rs"]
mod jukebox_atlas;

const VIEWER: &str = "org.ersatzrs.addon.video-jukebox";
const TEXT: &str = "org.ersatzrs.addon.jukebox-teletext";

async fn repertoire(fixture: &Fixture) {
    let pool = &fixture.state.pool;
    sqlx::raw_sql("UPDATE FFmpegProfile SET TranscodeVideo=1, VideoFormat=1 WHERE Id=1;
        INSERT INTO Collection(Id,Name,UseCustomPlaybackOrder) VALUES (60,'Music',0);
        INSERT INTO MediaItem(Id,LibraryPathId) VALUES (61,10),(62,10);
        INSERT INTO Artist(Id) VALUES (61);
        INSERT INTO MusicVideo(Id,ArtistId) VALUES (62,61);
        INSERT INTO MusicVideoMetadata(MusicVideoId,Title,MetadataKind,DateAdded,DateUpdated)
          VALUES (62,'Request clip',0,'2026-01-01','2026-01-01');
        INSERT INTO CollectionItem(CollectionId,MediaItemId) VALUES (60,62);
        INSERT INTO MediaVersion(Id,MusicVideoId,DateAdded,DateUpdated,Duration,Height,Width,VideoScanKind)
          VALUES (62,62,'2026-01-01','2026-01-01','00:03:00',720,1280,0);
        INSERT INTO MediaFile(MediaVersionId,Path,PathHash) VALUES (62,'synthetic.mp4','jukebox')")
        .execute(pool).await.unwrap();
    jukebox_viewer::publish_collection(pool, 60, VIEWER)
        .await
        .unwrap();
    jukebox_viewer::bind(pool, 1, 60, VIEWER, false)
        .await
        .unwrap();
}

async fn install(fixture: &Fixture) {
    let pool = &fixture.state.pool;
    let sources = list_local_addon_sources(pool).await.unwrap();
    assert_eq!(sources.len(), 1);
    for id in [VIEWER, TEXT] {
        install_addon_from_local_source(
            pool,
            &sources[0].id,
            id,
            false,
            &reviewed_offer(fixture, &sources[0].id, id).await,
            &AddonRuntimeContext::default(),
        )
        .await
        .unwrap();
        fixture
            .state
            .application
            .enable_addon(id.to_owned())
            .await
            .unwrap();
    }
    let application = &fixture.state.application;
    let snapshot = application
        .teletext_installation_snapshot(TEXT)
        .await
        .unwrap()
        .snapshot
        .unwrap();
    let access = saved(
        application
            .save_teletext_profile(&TeletextProfileSave {
                addon_id: TEXT.to_owned(),
                name: "Requests".to_owned(),
                settings: Vec::new(),
                existing: None,
                expected_installation: snapshot,
            })
            .await
            .unwrap(),
    );
    fixture.bind(1, &access.profile, None).await;
}

async fn change_code(fixture: &Fixture, code: u16) {
    let pool = &fixture.state.pool;
    let edition = jukebox_viewer::published_catalog(pool, 1)
        .await
        .unwrap()
        .unwrap();
    jukebox_viewer::renumber(pool, 60, &edition.generation, &[62], code)
        .await
        .unwrap();
}

fn assert_pages(saved: &SavedOriginalTeletextDesign, code: &str) {
    let service = saved.candidate().encoded().unwrap();
    let pages = &service.declared().semantic().base().pages;
    assert!(pages.iter().any(|page| page.address.page.get() == 200));
    assert!(text(service).contains("Captured Guide"));
    let page = pages
        .iter()
        .find(|page| page.address.page.get() == 300)
        .unwrap();
    let row = format!("{code} Request clip");
    assert!(page
        .rows
        .iter()
        .flat_map(|row| &row.runs)
        .any(|run| matches!(&run.content, TeletextRunContent::Text{text} if text.contains(&row))));
    // Inspect encoded Level 1 row payloads as carried by DVB data units.
    assert!(service
        .pages()
        .iter()
        .flat_map(EncodedTeletextAuthoredPage::data_units)
        .any(|unit| {
            let cells: Vec<u8> = unit[6..].iter().map(|b| b.reverse_bits() & 0x7f).collect();
            cells.windows(row.len()).any(|word| word == row.as_bytes())
        }));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires the official bundle with TV guide, video jukebox and jukebox teletext; isolated state/data directories and exact FFmpeg/ffprobe 9"]
async fn jukebox_teletext_managed_producers_encode_the_edited_code_and_fence_old_guide() {
    let (fixture, source_id) = repository_fixture().await;
    guide_capture::seed_guide(&fixture).await;
    install(&fixture).await;
    repertoire(&fixture).await;
    change_code(&fixture, 314).await;
    // A jukebox-only channel needs no TV-guide producer or guide input channels.
    let mut budget = guide_capture::read_budget();
    let source = capture_source_bound_teletext_guide_for_channel(
        &fixture.state.application,
        &fixture.state.pool,
        1,
        &[],
        guide(&[]).captured_at,
        &mut budget,
        designs::deadline(),
        GuideSnapshotDigestLimits {
            max_fields: source_limits().max_digest_fields,
            max_bytes: source_limits().max_digest_bytes,
        },
    )
    .await
    .unwrap();
    let standalone = source
        .prepare_document_candidate(
            &fixture.state.application,
            1,
            Some(TEXT),
            GENERATION,
            channel_documents::policy(),
            &mut budget,
        )
        .await
        .unwrap();
    assert!(text(standalone.encoded().unwrap()).contains("314 Request clip"));
    assert_eq!(
        standalone
            .encoded()
            .unwrap()
            .declared()
            .semantic()
            .base()
            .initial_page
            .get(),
        300
    );
    let initial = jukebox_atlas::assert_standalone(&fixture, "314").await;
    change_code(&fixture, 418).await;
    let republished = jukebox_atlas::assert_standalone(&fixture, "418").await;
    assert_ne!(initial, republished);
    install_guide(&fixture, &source_id).await;
    let day = profile(&fixture, "Programmes", &[]).await;
    fixture.bind(1, &day, None).await;
    // The guide lists channel 2, independently of the jukebox output on channel 1.
    let first = capture_and_save(&fixture, 1, None).await;
    assert_pages(&first, "418");
    let prior_request = fixture
        .state
        .application
        .teletext_publication_request(1)
        .await
        .unwrap()
        .map(|r| r.id);
    let TeletextPublicationMutation::Requested(pending) =
        request(&fixture, &first, prior_request).await
    else {
        panic!("current guide and jukebox publication")
    };
    let previous = pending.request().id;
    change_code(&fixture, 917).await;
    assert!(matches!(
        request(&fixture, &first, Some(previous)).await,
        TeletextPublicationMutation::Rejected(TeletextPublicationRejection::GuideChanged)
    ));
    let next = capture_and_save(&fixture, 1, Some((first.head().id, first.head().revision))).await;
    assert_pages(&next, "917");
    assert!(!text(next.candidate().encoded().unwrap()).contains("418 Request clip"));
    let TeletextPublicationMutation::Requested(pending) =
        request(&fixture, &next, Some(previous)).await
    else {
        panic!("updated jukebox guide must admit publication")
    };
    decode_transport(&fixture, pending).await;
}

async fn decode_transport(fixture: &Fixture, pending: RequestedOriginalTeletextPublication) {
    use crate::client_capture;
    use ersatzrs_web::transport::iptv::{
        teletext_binding::TeletextOutputContent,
        teletext_output::forward_teletext_output_with_content,
    };
    use std::{sync::Arc, time::Duration};
    let ffmpeg = client_capture::selected("ERSATZRS_TELETEXT_TEST_FFMPEG");
    client_capture::check_tools(&ffmpeg, &client_capture::selected("FFPROBE_PATH")).await;
    let source = client_capture::generate_source(&ffmpeg, fixture.root.path()).await;
    let mut source = tokio::fs::File::open(source).await.unwrap();
    let output = pending.into_output_candidate().unwrap();
    let mut stream = Vec::new();
    forward_teletext_output_with_content(
        &mut source,
        &mut stream,
        client_capture::output_policy(),
        TeletextOutputContent::Authored(Arc::clone(output.service())),
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    let transmitted = client_capture::decode_page_text(&ffmpeg, &stream, "300").await;
    assert!(transmitted.contains("917 Request clip"));
    assert!(!transmitted.contains("418 Request clip"));
    let guide = client_capture::decode_page_text(&ffmpeg, &stream, "200").await;
    assert!(
        !guide.trim().is_empty(),
        "the TV guide index must also be carried"
    );
}
