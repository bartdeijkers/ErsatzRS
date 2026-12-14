use ersatzrs_infra::{
    db,
    jukebox_viewer::{self as viewer, CodeIsland, ViewerError},
};

#[tokio::test]
async fn jukebox_draft_moves_to_free_codes_and_swaps_atomically() {
    let pool = db::init("sqlite::memory:").await.unwrap();
    sqlx::query("INSERT INTO Collection(Id,Name,UseCustomPlaybackOrder) VALUES (9,'Records',0)")
        .execute(&pool)
        .await
        .unwrap();
    let rows = [15,16,500,745,747].map(|id| serde_json::json!({"code":format!("{id:03}"),"media_item_id":id,"artist":"","title":"Track"}));
    let doc = serde_json::json!({"generation":"initial","title":"Jukebox","prompt":"Choose","entries":rows});
    sqlx::query("INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document) VALUES (9,'addon','digest','initial',?)").bind(doc.to_string()).execute(&pool).await.unwrap();
    for bad in [
        vec![(745, 15)],
        vec![(15, 1), (15, 2)],
        vec![(15, 1), (16, 1)],
        vec![(16, 0)],
        vec![(16, 1000)],
        vec![(15, 1), (8, 9)],
    ] {
        assert!(viewer::apply_code_draft(&pool, 9, "initial", &bad)
            .await
            .is_err());
    }
    let moves = [(745, 15), (747, 16), (15, 745), (16, 747), (500, 999)];
    viewer::apply_code_draft(&pool, 9, "initial", &moves)
        .await
        .unwrap();
    assert!(matches!(
        viewer::apply_code_draft(&pool, 9, "initial", &moves).await,
        Err(ViewerError::Changed)
    ));
    let next = viewer::collection_catalog(&pool, 9).await.unwrap().unwrap();
    assert_eq!(
        next.entries
            .iter()
            .map(|e| (e.code.as_str(), e.media_item_id))
            .collect::<Vec<_>>(),
        [
            ("015", 745),
            ("016", 747),
            ("745", 15),
            ("747", 16),
            ("999", 500)
        ]
    );
}

#[tokio::test]
async fn jukebox_migration_all_999_positions_can_be_swapped_without_losing_another_code() {
    let pool = db::init("sqlite::memory:").await.unwrap();
    sqlx::query("INSERT INTO Collection(Id,Name,UseCustomPlaybackOrder) VALUES (9,'Records',0)")
        .execute(&pool)
        .await
        .unwrap();
    let rows=(1..=999).map(|id|serde_json::json!({"code":format!("{id:03}"),"media_item_id":id,"artist":"","title":format!("Track {id}")})).collect::<Vec<_>>();
    let doc = serde_json::json!({"generation":"initial","title":"Jukebox","prompt":"Choose","entries":rows});
    sqlx::query("INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document) VALUES (9,'addon','digest','initial',?)").bind(doc.to_string()).execute(&pool).await.unwrap();
    viewer::save_island(
        &pool,
        9,
        "initial",
        CodeIsland {
            name: "Evening".into(),
            first: 900,
            last: 999,
        },
    )
    .await
    .unwrap();
    let generation = viewer::collection_catalog(&pool, 9)
        .await
        .unwrap()
        .unwrap()
        .generation;
    assert!(matches!(
        viewer::swap_codes(&pool, 9, "initial", 1, 999).await,
        Err(ViewerError::Changed)
    ));
    assert!(matches!(
        viewer::renumber(&pool, 9, &generation, &[1, 2], 899).await,
        Err(ViewerError::Range)
    ));
    assert!(matches!(
        viewer::renumber(&pool, 9, &generation, &[1, 2], 997).await,
        Err(ViewerError::Occupied)
    ));
    viewer::swap_codes(&pool, 9, &generation, 1, 999)
        .await
        .unwrap();
    let updated = viewer::collection_catalog(&pool, 9).await.unwrap().unwrap();
    assert_eq!(updated.entries.len(), 999);
    assert_eq!(
        (
            updated.entries[0].code.as_str(),
            updated.entries[0].media_item_id
        ),
        ("001", 999)
    );
    assert_eq!(
        (
            updated.entries[998].code.as_str(),
            updated.entries[998].media_item_id
        ),
        ("999", 1)
    );
    assert_eq!(updated.entries[997].media_item_id, 998);
    assert_eq!(viewer::code_islands(&pool, 9).await.unwrap()[0].first, 900);

    // Rearrange an arbitrary cycle without a spare code, including a code
    // inside a reserved range. An invalid edit must never publish a prefix.
    let g = &updated.generation;
    for invalid in [
        vec![(1, 2), (2, 2)],
        vec![(1, 2), (1, 3)],
        vec![(1, 2), (2, 3)],
        vec![(1, 0), (0, 1)],
        vec![(1, 1000), (1000, 1)],
    ] {
        assert!(viewer::rearrange_codes(&pool, 9, g, &invalid)
            .await
            .is_err());
    }
    viewer::rearrange_codes(&pool, 9, g, &[(1, 1), (2, 2)])
        .await
        .unwrap();
    let cycle = [(999, 1), (1, 2), (2, 999)];
    viewer::rearrange_codes(&pool, 9, g, &cycle).await.unwrap();
    assert!(matches!(
        viewer::rearrange_codes(&pool, 9, g, &cycle).await,
        Err(ViewerError::Changed)
    ));
    let next = viewer::collection_catalog(&pool, 9).await.unwrap().unwrap();
    assert_ne!(g, &next.generation);
    assert_eq!(next.entries[0].media_item_id, 1);
    assert_eq!(next.entries[1].media_item_id, 999);
    assert_eq!(next.entries[998].media_item_id, 2);
    assert_eq!(next.entries[997].media_item_id, 998);
    assert_eq!(viewer::code_islands(&pool, 9).await.unwrap()[0].first, 900);
    let all: Vec<_> = (1..=999).map(|from| (from, 1000 - from)).collect();
    viewer::rearrange_codes(&pool, 9, &next.generation, &all)
        .await
        .unwrap();
    let reversed = viewer::collection_catalog(&pool, 9).await.unwrap().unwrap();
    assert_eq!(reversed.entries.len(), 999);
    assert_eq!(reversed.entries[998].media_item_id, 1);
    assert_eq!(reversed.entries[0].media_item_id, 2);
}
