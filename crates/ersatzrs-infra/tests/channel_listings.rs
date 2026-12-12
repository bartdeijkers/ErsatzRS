mod common;

use ersatzrs_domain::{FFmpegProfileAudioFormat, FFmpegProfileVideoFormat};
use ersatzrs_infra::{
    channel_listings::{load_all_specs, load_channel_logo_paths, load_spec},
    repositories::make_repositories,
};
use sqlx::Executor;

#[tokio::test]
async fn channel_listings_share_codec_tags_and_keep_last_usable_logo() {
    let pool = common::test_db().await;
    common::seed_profile_and_channel(&make_repositories(pool.clone()), 1).await;
    pool.execute(
        "UPDATE FFmpegProfile SET VideoFormat=2, AudioFormat=2, VideoBitrate=4000 WHERE Id=1",
    )
    .await
    .unwrap();
    let spec = load_spec(&pool, 1).await.unwrap().unwrap();
    assert_eq!(spec.video_format, FFmpegProfileVideoFormat::Hevc);
    assert_eq!(spec.audio_format, FFmpegProfileAudioFormat::Ac3);
    assert_eq!(spec.video_bitrate, 4000);
    assert_eq!(load_all_specs(&pool).await.unwrap().get(&1), Some(&spec));
    assert!(load_spec(&pool, 2).await.unwrap().is_none());
    assert!(load_channel_logo_paths(&pool).await.unwrap().is_empty());
    pool.execute(
        "INSERT INTO Artwork(ChannelId,ArtworkKind,Path,DateAdded,DateUpdated)
                  VALUES (1,2,'first.png','2026','2026'),(1,2,'second.png','2026','2026'),
                         (1,2,'  ','2026','2026'),(1,1,'background.png','2026','2026')",
    )
    .await
    .unwrap();
    assert_eq!(
        load_channel_logo_paths(&pool).await.unwrap()[&1],
        "second.png"
    );
}
