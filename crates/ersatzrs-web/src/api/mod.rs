pub mod addon_list_options;
pub mod addon_media_lists;
pub mod addons;
pub mod artwork;
pub mod blocks;
pub(crate) mod channel_packages;
pub mod channels;
pub mod collections;
pub mod decos;
pub mod element_groups;
pub mod ffmpeg_profiles;
pub mod filler;
pub mod graphics_elements;
pub mod machine;
pub mod machine_collections;
pub mod machine_operations;
pub mod machine_profiles;
pub mod maintenance;
pub mod media_actions;
pub mod media_sources;
pub mod onboarding;
pub mod playlists;
pub mod playouts;
pub mod rerun_collections;
pub mod schedules;
pub mod search;
pub mod sessions;
pub mod settings;
pub mod teletext;
pub mod teletext_editorial;
pub mod teletext_elements;
pub mod templates;
pub mod troubleshooting;
pub mod watermarks;

#[cfg(test)]
mod machine_crud_tests;

#[cfg(test)]
mod local_library_tests;
