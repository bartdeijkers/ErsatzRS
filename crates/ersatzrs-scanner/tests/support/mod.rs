//! Exercise the public scan entry point with the same adapter as the CLI.
use ersatzrs_infra::local_scan::SqliteLocalScanRepository;
use ersatzrs_scanner::{LocalScanConfig, LocalScanReport, Result};

pub async fn scan_local_library(
    pool: &sqlx::SqlitePool,
    config: &LocalScanConfig,
) -> Result<LocalScanReport> {
    let store = SqliteLocalScanRepository::new(pool.clone());
    ersatzrs_scanner::scan_local_library(&store, config).await
}
