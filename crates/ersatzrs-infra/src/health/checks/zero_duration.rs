use super::super::{
    async_trait, sqlx_error, Db, HealthCheck, HealthCheckResult, HealthCheckStatus, Pool, Result,
    Row,
};
use futures_util::TryStreamExt as _;
use std::path::Path;

pub(crate) struct ZeroDurationHealthCheck {
    pool: Pool<Db>,
}

impl ZeroDurationHealthCheck {
    pub(crate) fn new(pool: Pool<Db>) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl HealthCheck for ZeroDurationHealthCheck {
    fn title(&self) -> &'static str {
        "Zero Duration"
    }

    async fn check(&self) -> Result<HealthCheckResult> {
        let mut rows = sqlx::query(
            r#"SELECT mf."Path", mv."ImageId"
               FROM "MediaVersion" mv
               INNER JOIN "MediaFile" mf ON mf."MediaVersionId" = mv."Id"
               WHERE (mv."Duration" = '00:00:00'
                  OR mv."Duration" LIKE '00:00:00.%')
                 AND mv."RemoteStreamId" IS NULL
               ORDER BY mf."Path", mf."Id""#,
        )
        .fetch(&self.pool)
        .try_chunks(super::ROW_BATCH_SIZE);

        let mut count = 0_usize;
        let mut paths = Vec::new();
        while let Some(batch) = rows.try_next().await.map_err(|error| sqlx_error(error.1))? {
            for row in &batch {
                // Non-image files beyond the sample need no path decoding.
                let image_id = row.try_get::<Option<i64>, _>(1).ok().flatten();
                if image_id.is_some() || count < 5 {
                    let path = row.try_get::<Option<&str>, _>(0).ok().flatten();
                    if image_id.is_some() && is_static_image_path(path) {
                        continue;
                    }
                    // Count missing path labels toward the five sample slots.
                    if count < 5 {
                        paths.extend(path.map(str::to_owned));
                    }
                }
                count += 1;
            }
        }
        drop(rows);

        // Static files can legitimately have no probed duration. Their folder
        // override must still be usable by scheduling, including after import.
        let mut overrides =
            sqlx::query_scalar::<_, f64>(r#"SELECT "DurationSeconds" FROM "ImageFolderDuration""#)
                .fetch(&self.pool);
        let mut invalid = 0_usize;
        while let Some(value) = overrides.try_next().await.map_err(sqlx_error)? {
            if value < 0.01
                || std::time::Duration::try_from_secs_f64(value)
                    .ok()
                    .and_then(|d| ersatzrs_time::Duration::from_std(d).ok())
                    .is_none()
            {
                invalid += 1;
            }
        }
        if invalid > 0 {
            return Ok(HealthCheckResult::new(
                self.title(),
                HealthCheckStatus::Warning,
                format!("{invalid} invalid image folder durations. Set or clear them in the image browser. {count} files with zero duration."),
                format!("{invalid} invalid image folder durations, {count} files with zero duration"),
            ));
        }

        if count == 0 {
            return Ok(HealthCheckResult::pass(self.title()));
        }

        Ok(HealthCheckResult::new(
            self.title(),
            HealthCheckStatus::Warning,
            format!(
                "There are {count} files with zero duration, including the following: {}",
                paths.join(", ")
            ),
            format!("There are {count} files with zero duration"),
        ))
    }
}

fn is_static_image_path(path: Option<&str>) -> bool {
    let Some(path) = path.map(str::trim).filter(|path| !path.is_empty()) else {
        return false;
    };
    let path = path
        .split_once('#')
        .map_or(path, |(before_fragment, _)| before_fragment);
    let path = path
        .split_once('?')
        .map_or(path, |(before_query, _)| before_query);
    let Some(extension) = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
    else {
        return false;
    };

    // There is no persisted frame-count/animated flag for image media versions,
    // so only formats that are conventionally still images are ignored here.
    // Animated-capable image paths such as .gif, .webp, .apng, and .avif remain
    // warning candidates until probing records a non-zero media duration.
    matches!(
        extension.as_str(),
        "jpg" | "jpeg" | "png" | "bmp" | "tif" | "tiff" | "heic" | "heif" | "ico"
    )
}
