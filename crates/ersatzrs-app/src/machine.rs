//! Machine operations reuse the existing scheduler, scan admission and worker registry.

use crate::{
    commands::{
        RequestPlayoutBuild, RequestPlayoutBuildOutcome, RequestScanOutcome, RequestShowScan,
    },
    ApplicationServices, Result,
};
use ersatzrs_core::repositories::ChannelAdminListRow;
use ersatzrs_core::scheduling::PlayoutBuildMode;
use ersatzrs_domain::Resolution;

impl ApplicationServices {
    /// Include disabled channels in the same ordered snapshot as the admin list.
    ///
    /// # Errors
    /// Returns an application error if the repository operation fails.
    pub async fn channels_for_api(&self) -> Result<Vec<ChannelAdminListRow>> {
        Ok(self
            .ports
            .channels()
            .list_admin_rows(true, 0, u32::MAX)
            .await?)
    }

    /// Find a saved resolution by its exact display name.
    ///
    /// # Errors
    /// Returns an application error if the repository operation fails.
    pub async fn resolution_by_name(&self, name: &str) -> Result<Option<Resolution>> {
        Ok(self
            .ports
            .ffmpeg_profiles()
            .list_resolutions()
            .await?
            .into_iter()
            .find(|r| r.name == name))
    }

    /// The machine endpoint always requests `Reset`, including Classic. The
    /// interactive single-playout action maps Classic to `Refresh` instead.
    ///
    /// # Errors
    /// Returns an application error if the repository operation fails.
    pub async fn reset_channel_playout(
        &self,
        number: &str,
    ) -> Result<Option<RequestPlayoutBuildOutcome>> {
        let Some(id) = self.ports.playouts().id_for_channel_number(number).await? else {
            return Ok(None);
        };
        Ok(Some(self.request_playout_build(RequestPlayoutBuild::new(
            id,
            PlayoutBuildMode::Reset,
        ))))
    }

    /// A machine request for one show must never expand into a local library scan.
    ///
    /// # Errors
    /// Returns an application error if the repository operation fails.
    pub async fn scan_show_by_title(
        &self,
        library_id: i64,
        title: &str,
        deep: bool,
    ) -> Result<Option<RequestScanOutcome>> {
        let libraries = self.ports.libraries();
        let Some(id) = libraries.show_by_title(library_id, title).await? else {
            return Ok(None);
        };
        Ok(Some(
            self.request_show_scan(RequestShowScan::provider_only(library_id, id, deep))
                .await,
        ))
    }

    /// Return idle database caches to the allocator without disturbing active workers.
    ///
    /// # Errors
    /// Returns an application error if the repository operation fails.
    pub async fn release_idle_memory(&self, force: bool) -> Result<()> {
        self.ports.media_items().release_idle_memory(force).await?;
        Ok(())
    }
}
