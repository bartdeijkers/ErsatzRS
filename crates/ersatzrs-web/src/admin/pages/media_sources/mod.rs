pub mod emby;
pub mod jellyfin;
pub mod local;
pub mod plex;
mod remote_editors;

// Remote source lists, connection pages and both editors share these styles.
#[allow(dead_code)]
mod style {
    stylance::import_crate_style!(s, "src/admin/pages/media_sources/shared.module.css");
    pub use s::*;
}
