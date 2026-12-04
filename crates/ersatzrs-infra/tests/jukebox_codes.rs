use ersatzrs_infra::{
    db,
    jukebox_viewer::{self as viewer, CodeIsland, ViewerError},
};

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
}
