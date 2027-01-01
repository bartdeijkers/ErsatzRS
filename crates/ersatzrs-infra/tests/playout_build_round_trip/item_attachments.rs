use super::common;
use ersatzrs_core::{repositories::PlayoutRepository, scheduling::SchedulingResult};
use ersatzrs_domain::{Playout, PlayoutItem, PlayoutItemGraphicsElement, PlayoutScheduleKind};
use ersatzrs_infra::repositories::make_repositories;
use ersatzrs_time::Duration;
use sqlx::Executor;

fn scheduled_item(second: i64) -> PlayoutItem {
    let start = common::fixed_time() + Duration::seconds(second);
    PlayoutItem {
        start,
        finish: start + Duration::seconds(1),
        out_point: Duration::seconds(1),
        ..common::playout_item(0, 1, 1)
    }
}

#[tokio::test]
async fn playout_attachments_follow_item_ids_across_batches_and_publication() {
    let pool = common::test_db().await;
    let repos = make_repositories(pool.clone());
    common::seed_profile_and_channel(&repos, 1).await;
    common::seed_media_graph(&pool).await;
    pool.execute(
        r#"INSERT INTO "Playout" ("Id", "ChannelId", "ScheduleKind", "Seed")
           VALUES (1, 1, 'Block', 42);
           INSERT INTO "ChannelWatermark" (
               "Id", "DurationSeconds", "FrequencyMinutes", "HorizontalMarginPercent",
               "ImageSource", "Location", "Mode", "Name", "Opacity",
               "PlaceWithinSourceContent", "Size", "VerticalMarginPercent", "WidthPercent", "ZIndex"
           ) VALUES (3, 30, 10, 0, 0, 0, 1, 'first', 100, 0, 0, 0, 10, 0),
                    (7, 30, 10, 0, 0, 0, 1, 'second', 100, 0, 0, 0, 10, 1);
           INSERT INTO "GraphicsElement" ("Id", "Kind", "Name")
           VALUES (4, 1, 'first'), (8, 1, 'second')"#,
    )
    .await
    .unwrap();
    let playout = Playout {
        id: 1,
        channel_id: 1,
        schedule_kind: PlayoutScheduleKind::Block,
        seed: 42,
        ..Default::default()
    };
    // The last insert sorts first. Two equal starts must retain their ID order.
    let mut added_items = (1..=500).map(scheduled_item).collect::<Vec<_>>();
    added_items[1] = scheduled_item(1);
    added_items.push(scheduled_item(0));
    added_items[500].graphics_element_ids = vec![8];
    added_items[498].watermark_ids = vec![7, 3];
    added_items[498].graphics_elements = vec![
        PlayoutItemGraphicsElement {
            graphics_element_id: Some(8),
            variables: Some(r#"{"title":"First batch"}"#.to_owned()),
            ..Default::default()
        },
        PlayoutItemGraphicsElement {
            graphics_element_id: Some(4),
            ..Default::default()
        },
    ];
    added_items[499].watermark_ids = vec![3];
    added_items[499].graphics_element_ids = vec![8, 4];
    let result = SchedulingResult {
        added_items,
        ..Default::default()
    };
    let mut draft = repos
        .playout
        .prepare_build_result(&result, &playout, Duration::zero())
        .await
        .unwrap();
    let start = common::fixed_time();
    let finish = start + Duration::seconds(501);
    let items = draft.items_in_range(start, finish).await.unwrap();
    assert_eq!(items.len(), 501);
    assert!(items[0].id > items[500].id);
    assert!(items[1].id < items[2].id);
    assert_eq!(items[0].graphics_element_ids, [8]);
    assert!(items[1..499]
        .iter()
        .all(|item| item.watermark_ids.is_empty()
            && item.graphics_element_ids.is_empty()
            && item.graphics_elements.is_empty()));
    assert_eq!(items[499].watermark_ids, [3, 7]);
    assert_eq!(items[500].watermark_ids, [3]);
    assert_graphics(&items[499], Some(r#"{"title":"First batch"}"#));
    assert_graphics(&items[500], None);
    draft.commit().await.unwrap();
    check_scheduler_projection(&pool, &items).await;

    // Abandon an unpublished reset. The original items and all their
    // attachments must still be visible on the next committed read.
    let reset = SchedulingResult {
        clear_items: true,
        ..Default::default()
    };
    let mut pending = repos
        .playout
        .prepare_build_result(&reset, &playout, Duration::zero())
        .await
        .unwrap();
    assert!(pending
        .items_in_range(start, finish)
        .await
        .unwrap()
        .is_empty());
    drop(pending);

    for size in [0, 1, 499, 500, 501] {
        let end = start + Duration::seconds(size);
        let loaded = repos.playout.items_in_range(1, start, end).await.unwrap();
        assert_eq!(loaded, items[..usize::try_from(size).unwrap()]);
    }
}

fn assert_graphics(item: &PlayoutItem, variables: Option<&str>) {
    assert_eq!(item.graphics_element_ids, [4, 8]);
    assert_eq!(item.graphics_elements.len(), 2);
    for (element, id) in item.graphics_elements.iter().zip([4, 8]) {
        assert_eq!(element.playout_item_id, item.id);
        assert_eq!(element.graphics_element_id, Some(id));
    }
    assert_eq!(item.graphics_elements[0].variables, None);
    assert_eq!(item.graphics_elements[1].variables.as_deref(), variables);
}

async fn check_scheduler_projection(pool: &sqlx::SqlitePool, items: &[PlayoutItem]) {
    let reference = make_repositories(pool.clone())
        .scheduling
        .block_reference_data(1, common::fixed_time(), 1, Duration::zero())
        .await
        .unwrap();
    // Scheduling historically reads only the ordered IDs. Publication also
    // needs the per-item variables, including those on the batch boundary.
    let mut expected = items.to_vec();
    for item in &mut expected {
        item.graphics_elements.clear();
    }
    assert_eq!(reference.existing_items, expected);
}
