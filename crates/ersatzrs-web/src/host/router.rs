use axum::{
    extract::{DefaultBodyLimit, Request},
    http::{header, HeaderValue, StatusCode},
    middleware,
    response::{IntoResponse as _, Response},
    routing::{delete, get, post, put},
    Router,
};
use tower_http::{
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

#[cfg(feature = "development-routes")]
use crate::transport::dev_stream;
use crate::{
    admin::app::{shell, App},
    api,
    host::assets::{resolve_pkg_dir, resolve_public_dir},
    host::state::AppState,
    transport::{hdhr, iptv},
};
use leptos::prelude::*;
use leptos_axum::{generate_route_list, LeptosRoutes};

#[allow(clippy::too_many_lines)]
pub fn build_app(app_state: AppState) -> Router {
    let api_key = app_state.api_key.clone();
    let jukebox = app_state.repositories.jukebox.clone();
    let conf = super::config::leptos_configuration();
    let leptos_options = conf.leptos_options;
    let routes = web_routes(super::config::development_routes_enabled());
    let pkg_dir = resolve_pkg_dir(&leptos_options);
    let public_dir = resolve_public_dir(&leptos_options);
    let output_name = leptos_options.output_name.clone();

    let leptos_options_clone = leptos_options.clone();
    let app_state_for_shell = app_state.clone();
    let app_state_for_leptos = app_state.clone();
    let mut leptos_router: Router = Router::new()
        .leptos_routes_with_context(
            &leptos_options,
            routes,
            move || provide_context(app_state_for_leptos.clone()),
            move || shell(leptos_options_clone.clone(), app_state_for_shell.clone()),
        )
        .route(
            "/channels/",
            get(|| async { axum::response::Redirect::permanent("/channels") }),
        )
        .route_layer(middleware::from_fn(super::health_document::normalize))
        .with_state(leptos_options);

    if let Some(public_dir) = public_dir.clone() {
        tracing::info!(public_dir = %public_dir.display(), "serving web public assets");
        leptos_router = leptos_router.nest_service("/public", ServeDir::new(public_dir));
    } else {
        tracing::warn!(
            "web public assets not found; admin styling and static images are unavailable"
        );
    }

    if let Some(pkg_dir) = pkg_dir {
        tracing::info!(pkg_dir = %pkg_dir.display(), "serving Leptos hydration assets");
        let bg_wasm_name = format!("{output_name}_bg.wasm");
        let cargo_leptos_wasm_name = format!("{output_name}.wasm");
        let bg_wasm_path = pkg_dir.join(&bg_wasm_name);
        let cargo_leptos_wasm_path = pkg_dir.join(&cargo_leptos_wasm_name);
        let mut package = Router::new();
        if !bg_wasm_path.is_file() && cargo_leptos_wasm_path.is_file() {
            tracing::info!(
                from = %cargo_leptos_wasm_path.display(),
                to = %format!("/pkg/{bg_wasm_name}"),
                "serving cargo-leptos wasm output under wasm-bindgen filename"
            );
            package = package.route_service(
                &format!("/pkg/{bg_wasm_name}"),
                ServeFile::new(cargo_leptos_wasm_path),
            );
        }
        // Release URLs are stable across upgrades. Revalidate the JS and WASM
        // together so a cached module cannot load another build's imports.
        let package =
            package
                .nest_service("/pkg", ServeDir::new(pkg_dir))
                .layer(middleware::map_response(
                    |mut response: Response| async move {
                        response
                            .headers_mut()
                            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
                        response
                    },
                ));
        leptos_router = leptos_router.merge(package);
    } else {
        tracing::warn!(
            "Leptos pkg assets not found; admin actions that require browser hydration are disabled. Build assets with `(cd crates/ersatzrs-web && cargo leptos build)` before running ersatzrs-web."
        );
    }

    let api_router: Router =
        Router::new()
            .route("/healthz", get(super::bootstrap::healthz))
            .route("/api/openapi.json", get(super::api_security::openapi))
            .route("/api/version", get(api::machine_operations::version))
            .route("/api/channels", get(api::machine_operations::channels))
            .route(
                "/api/channels/{channelNumber}/playout/reset",
                post(api::machine_operations::reset),
            )
            .route(
                "/api/session/{channelNumber}",
                delete(api::machine_operations::stop),
            )
            .route(
                "/api/libraries/{id}/scan",
                post(api::machine_operations::scan),
            )
            .route(
                "/api/libraries/{id}/scan-show",
                post(api::machine_operations::scan_show),
            )
            .route(
                "/api/maintenance/gc",
                get(api::machine_operations::release_memory),
            )
            .route(
                "/api/ffmpeg/resolution/by-name/{name}",
                get(api::machine_operations::resolution),
            )
            .route("/api/ffmpeg/profiles", get(api::machine_profiles::list))
            .route(
                "/api/ffmpeg/profiles/new",
                post(api::machine_profiles::create),
            )
            .route(
                "/api/ffmpeg/profiles/update",
                put(api::machine_profiles::update),
            )
            .route(
                "/api/ffmpeg/delete/{id}",
                delete(api::machine_profiles::delete),
            )
            .route(
                "/api/collections/smart",
                get(api::machine_collections::list),
            )
            .route(
                "/api/collections/smart/new",
                post(api::machine_collections::create),
            )
            .route(
                "/api/collections/smart/update",
                put(api::machine_collections::update),
            )
            .route(
                "/api/collections/smart/delete/{id}",
                delete(api::machine_collections::delete),
            )
            .route(
                "/api/maintenance/empty_trash",
                post(api::maintenance::empty_trash),
            )
            .route("/api/sessions", get(api::sessions::list_sessions))
            .route(
                "/changelog.md",
                get(crate::admin::release_notes::full_changelog),
            )
            .route(
                "/api/maintenance/clean_artwork",
                post(api::maintenance::clean_artwork),
            )
            .route(
                "/admin-api/graphics-elements/author",
                post(crate::api::graphics_elements::author),
            )
            .route(
                "/admin-api/system/health/refresh",
                post(api::maintenance::refresh_health),
            )
            .route(
                "/admin-api/addons/package",
                post(api::addons::upload_addon_package).layer(DefaultBodyLimit::max(
                    api::addons::MAX_ADDON_UPLOAD_BYTES + 1024 * 1024,
                )),
            )
            .route(
                "/admin-api/addon-media-lists/artwork",
                post(api::addon_media_lists::upload_artwork).layer(DefaultBodyLimit::max(
                    api::addon_media_lists::MAX_ARTWORK_REQUEST_BYTES,
                )),
            )
            .route(
                "/admin-api/addon-media-lists/artwork/{upload_id}",
                get(api::addon_media_lists::uploaded_artwork),
            )
            .route(
                "/admin-api/addons/file-review",
                post(api::addons::file_review::prepare).layer(DefaultBodyLimit::max(
                    api::addons::file_review::MAX_REPOSITORY_UPLOAD_BYTES + 1024 * 1024,
                )),
            )
            .route(
                "/admin-api/addons/file-review/confirm",
                post(api::addons::file_review::confirm),
            )
            .route(
                "/admin-api/addons/file-review/cancel",
                post(api::addons::file_review::cancel),
            )
            .route(
                "/admin-api/addons/unknown-sources",
                post(api::addons::file_review::set_unknown_sources),
            )
            .route(
                "/admin-api/addons/rescan",
                post(api::addons::file_review::rescan),
            )
            .route(
                "/admin-api/addons/official-source/automatic",
                post(api::addons::save_official_source_policy),
            )
            .route(
                "/admin-api/addons/official-source",
                post(api::addons::change_official_source),
            )
            .route(
                "/admin-api/addons/repository-bundle",
                post(api::addons::upload_repository_bundle).layer(DefaultBodyLimit::max(
                    api::addons::file_review::MAX_REPOSITORY_UPLOAD_BYTES + 1024 * 1024,
                )),
            )
            .route(
                "/admin-api/addons/repository-bundle/remove",
                post(api::addons::remove_repository_bundle),
            )
            .route(
                "/admin-api/addons/installed-icon/{addon_id}",
                get(api::addons::installed_icon),
            )
            .route(
                "/admin-api/addons/source-icon/{source_id}/{addon_id}",
                get(api::addons::source_icon),
            )
            .route(
                "/admin-api/blocks/spacing-presets/save",
                post(api::blocks::save_spacing_preset),
            )
            .route(
                "/admin-api/blocks/items/save",
                post(api::blocks::save_block_items_form),
            )
            .route(
                "/admin-api/collections/save",
                post(api::collections::save_collection_form),
            )
            .route(
                "/admin-api/search/quick-filters",
                get(api::search::apply_quick_filters),
            )
            .route(
                "/admin-api/saved-searches/load",
                post(api::search::load_saved_search_form),
            )
            .route(
                "/admin-api/saved-searches/save",
                post(api::search::save_saved_search_form),
            )
            .route(
                "/admin-api/smart-collections/save",
                post(api::collections::save_smart_collection_form),
            )
            .route(
                "/admin-api/multi-collections/save",
                post(api::collections::save_multi_collection_form),
            )
            .route(
                "/admin-api/multi-collections/delete",
                post(api::collections::delete_multi_collection_form),
            )
            .route(
                "/admin-api/teletext/profile/save",
                post(api::teletext::save_profile).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/atlas/theme",
                post(api::teletext::atlas::save_theme).layer(DefaultBodyLimit::max(4096)),
            )
            .route(
                "/admin-api/teletext/atlas/save",
                post(api::teletext::atlas::save).layer(DefaultBodyLimit::max(96 * 1024)),
            )
            .route(
                "/admin-api/teletext/atlas/picture",
                post(api::teletext::atlas::picture).layer(DefaultBodyLimit::max(96 * 1024)),
            )
            .route(
                "/admin-api/teletext/guide/setup",
                post(api::teletext::setup_guide).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/guide/publish",
                post(api::teletext::publish_guide).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/source/enable",
                post(api::teletext::enable_source).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/binding/save",
                post(api::teletext::save_binding).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/capacity/{channel}/import",
                post(api::teletext::import_capacity).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/guide/recheck",
                post(api::teletext::recheck_guide).layer(DefaultBodyLimit::max(1024)),
            )
            .route(
                "/admin-api/teletext/capacity/apply",
                post(api::teletext::apply_capacity).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/binding/off",
                post(api::teletext::off).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/prepare",
                post(api::teletext::prepare_design).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/request-publication",
                post(api::teletext::request_publication).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/export",
                post(api::teletext_editorial::export_design).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/add-object",
                post(api::teletext_editorial::add_object).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/add-resource-bank",
                post(api::teletext_editorial::add_resource_bank).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/announce-object-subpages",
                post(api::teletext_editorial::announce_object_subpages).layer(
                    DefaultBodyLimit::max(api::teletext::MAX_TELETEXT_FORM_BYTES),
                ),
            )
            .route(
                "/admin-api/teletext/design/attach-object-page",
                post(api::teletext_editorial::attach_object_page).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/restore-page-attachment",
                post(api::teletext_editorial::restore_page_attachment).layer(
                    DefaultBodyLimit::max(api::teletext::MAX_TELETEXT_FORM_BYTES),
                ),
            )
            .route(
                "/admin-api/teletext/design/choose-object-pages",
                post(api::teletext_editorial::choose_object_pages).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/copy-object",
                post(api::teletext_editorial::copy_object).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/remove-unused-object",
                post(api::teletext_editorial::remove_unused_object).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/choose-secondary-default",
                post(api::teletext_editorial::choose_secondary_default).layer(
                    DefaultBodyLimit::max(api::teletext::MAX_TELETEXT_FORM_BYTES),
                ),
            )
            .route(
                "/admin-api/teletext/design/import",
                post(api::teletext_editorial::import_design).layer(DefaultBodyLimit::max(
                    api::teletext_editorial::MAX_TELETEXT_EDITOR_UPLOAD_BYTES,
                )),
            )
            .route(
                "/admin-api/teletext/design/publish",
                post(api::teletext::publish_design).layer(DefaultBodyLimit::max(
                    api::teletext::MAX_TELETEXT_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/channels/packages/manage",
                post(api::channel_packages::manage)
                    .layer(DefaultBodyLimit::max(1024))
                    .layer(middleware::from_fn(super::form_origin::same_origin)),
            )
            .route(
                "/admin-api/channels/packages/preview",
                post(api::channel_packages::preview)
                    .layer(DefaultBodyLimit::max(api::channel_packages::BODY_LIMIT))
                    .layer(middleware::from_fn(super::form_origin::same_origin)),
            )
            .route(
                "/admin-api/channels/packages/confirm",
                post(api::channel_packages::confirm)
                    .layer(DefaultBodyLimit::max(1024))
                    .layer(middleware::from_fn(super::form_origin::same_origin)),
            )
            .route(
                "/admin-api/channels/packages/cancel",
                post(api::channel_packages::cancel)
                    .layer(DefaultBodyLimit::max(1024))
                    .layer(middleware::from_fn(super::form_origin::same_origin)),
            )
            .route(
                "/admin-api/channels/save",
                post(api::channels::save_channel_form),
            )
            .route(
                "/admin-api/channels/numbers/save",
                post(api::channels::save_channel_numbers_form),
            )
            .route(
                "/admin-api/channels/save-multipart",
                post(api::channels::save_channel_multipart_form)
                    .layer(DefaultBodyLimit::max(api::watermarks::max_upload_bytes())),
            )
            .route(
                "/admin-api/channels/logo",
                post(api::channels::upload_channel_logo)
                    .layer(DefaultBodyLimit::max(api::watermarks::max_upload_bytes())),
            )
            .route(
                "/admin-api/ffmpeg/save",
                post(api::ffmpeg_profiles::save_ffmpeg_profile_form),
            )
            .route(
                "/admin-api/settings/ffmpeg/save",
                post(api::settings::save_ffmpeg_settings_form),
            )
            .route(
                "/admin-api/settings/ffmpeg/resolutions/add",
                post(api::settings::add_custom_resolution_form),
            )
            .route(
                "/admin-api/settings/ffmpeg/resolutions/delete",
                post(api::settings::delete_custom_resolution_form),
            )
            .route(
                "/admin-api/settings/logging/save",
                post(api::settings::save_logging_settings_form),
            )
            .route(
                "/admin-api/settings/hdhr/save",
                post(api::settings::save_hdhr_settings_form),
            )
            .route(
                "/admin-api/settings/scanner/save",
                post(api::settings::save_scanner_settings_form),
            )
            .route(
                "/admin-api/settings/playout/save",
                post(api::settings::save_playout_settings_form),
            )
            .route(
                "/admin-api/settings/ui/save",
                post(api::settings::save_ui_settings_form),
            )
            .route(
                "/admin-api/settings/ui/windows-startup",
                post(api::settings::save_windows_startup_form),
            )
            .route("/admin-api/settings/ui/theme", get(api::settings::ui_theme))
            .route(
                "/admin-api/settings/xmltv/save",
                post(api::settings::save_xmltv_settings_form),
            )
            .route(
                "/admin-api/filler-presets/save",
                post(api::filler::save_filler_preset_form),
            )
            .route(
                "/admin-api/filler-presets/delete",
                post(api::filler::delete_filler_preset_form),
            )
            .route(
                "/admin-api/playlists/groups/create",
                post(api::playlists::create_playlist_group_form),
            )
            .route(
                "/admin-api/playlists/create",
                post(api::playlists::create_playlist_form),
            )
            .route(
                "/admin-api/playlists/groups/delete",
                post(api::playlists::delete_playlist_group_form),
            )
            .route(
                "/admin-api/playlists/delete",
                post(api::playlists::delete_playlist_form),
            )
            .route(
                "/admin-api/playlists/save",
                post(api::playlists::save_playlist_form),
            )
            .route(
                "/admin-api/playouts/create",
                post(api::playouts::create_playout_form),
            )
            .route(
                "/admin-api/rerun-collections/save",
                post(api::rerun_collections::save_rerun_collection_form),
            )
            .route(
                "/admin-api/rerun-collections/delete",
                post(api::rerun_collections::delete_rerun_collection_form),
            )
            .route(
                "/admin-api/schedules/save",
                post(api::schedules::save_schedule_form),
            )
            .route(
                "/admin-api/schedules/delete",
                post(api::schedules::delete_schedule_form),
            )
            .route(
                "/admin-api/schedules/copy",
                post(api::schedules::copy_schedule_form),
            )
            .route(
                "/admin-api/schedules/items/save",
                post(api::schedules::save_schedule_items_form),
            )
            .route(
                "/admin-api/templates/groups/create",
                post(api::templates::create_template_group_form),
            )
            .route(
                "/admin-api/templates/create",
                post(api::templates::create_template_form),
            )
            .route(
                "/admin-api/templates/groups/delete",
                post(api::templates::delete_template_group_form),
            )
            .route(
                "/admin-api/templates/delete",
                post(api::templates::delete_template_form),
            )
            .route(
                "/admin-api/templates/copy",
                post(api::templates::copy_template_form),
            )
            .route(
                "/admin-api/templates/items/save",
                post(api::templates::save_template_items_form),
            )
            .route(
                "/admin-api/decos/groups/create",
                post(api::decos::create_deco_group_form),
            )
            .route(
                "/admin-api/decos/create",
                post(api::decos::create_deco_form),
            )
            .route("/admin-api/decos/save", post(api::decos::save_deco_form))
            .route(
                "/admin-api/decos/groups/delete",
                post(api::decos::delete_deco_group_form),
            )
            .route(
                "/admin-api/decos/delete",
                post(api::decos::delete_deco_form),
            )
            .route(
                "/admin-api/deco-templates/groups/create",
                post(api::decos::create_deco_template_group_form),
            )
            .route(
                "/admin-api/deco-templates/create",
                post(api::decos::create_deco_template_form),
            )
            .route(
                "/admin-api/deco-templates/groups/delete",
                post(api::decos::delete_deco_template_group_form),
            )
            .route(
                "/admin-api/deco-templates/delete",
                post(api::decos::delete_deco_template_form),
            )
            .route(
                "/admin-api/deco-templates/items/save",
                post(api::decos::save_deco_template_items_form),
            )
            .route(
                "/media/addon-lists/{id}",
                post(crate::admin::pages::media::addon_lists::workspace::actions::post)
                    .layer(DefaultBodyLimit::max(
                    crate::admin::pages::media::addon_lists::workspace::actions::MAX_REQUEST_BYTES,
                )),
            )
            .route(
                "/media/addon-lists/{id}/settings",
                post(crate::admin::pages::media::addon_lists::workspace::actions::post)
                    .layer(DefaultBodyLimit::max(
                    crate::admin::pages::media::addon_lists::workspace::actions::MAX_REQUEST_BYTES,
                )),
            )
            .route(
                "/media/addon-lists/{id}/playback",
                post(crate::admin::pages::media::addon_lists::workspace::actions::post)
                    .layer(DefaultBodyLimit::max(
                    crate::admin::pages::media::addon_lists::workspace::actions::MAX_REQUEST_BYTES,
                )),
            )
            .route(
                "/media/addon-lists/{id}/activity",
                post(crate::admin::pages::media::addon_lists::workspace::actions::post)
                    .layer(DefaultBodyLimit::max(
                    crate::admin::pages::media::addon_lists::workspace::actions::MAX_REQUEST_BYTES,
                )),
            )
            .route(
                "/media/addon-lists/{id}/artwork",
                post(crate::admin::pages::media::addon_lists::workspace::actions::post)
                    .layer(DefaultBodyLimit::max(
                    crate::admin::pages::media::addon_lists::workspace::actions::MAX_REQUEST_BYTES,
                )),
            )
            .route(
                "/media/addon-lists/{id}/items/{item_id}",
                post(crate::admin::pages::media::addon_lists::workspace::actions::post)
                    .layer(DefaultBodyLimit::max(
                    crate::admin::pages::media::addon_lists::workspace::actions::MAX_REQUEST_BYTES,
                )),
            )
            .route(
                "/admin-api/addon-lists/add",
                post(api::addon_media_lists::add_addon_media_list_form),
            )
            .route(
                "/admin-api/addon-lists/disk-warning",
                post(api::addon_media_lists::save_addon_media_list_disk_warning_form)
                    .layer(DefaultBodyLimit::max(4096)),
            )
            .route(
                "/admin-api/addon-lists/options/test-access",
                post(api::addon_list_options::test_access).layer(DefaultBodyLimit::max(4096)),
            )
            .route(
                "/admin-api/addon-lists/options/cancel-access",
                post(api::addon_list_options::cancel_access).layer(DefaultBodyLimit::max(4096)),
            )
            .route(
                "/admin-api/addon-lists/options/edit",
                post(api::addon_list_options::edit).layer(DefaultBodyLimit::max(
                    crate::admin::server_fns::addon_list_options::MAX_OPTION_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/addon-lists/options/change",
                post(api::addon_list_options::change).layer(DefaultBodyLimit::max(
                    crate::admin::server_fns::addon_list_options::MAX_OPTION_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/addon-lists/options/apply",
                post(api::addon_list_options::apply).layer(DefaultBodyLimit::max(
                    crate::admin::server_fns::addon_list_options::MAX_OPTION_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/addon-lists/options/undo",
                post(api::addon_list_options::undo).layer(DefaultBodyLimit::max(
                    crate::admin::server_fns::addon_list_options::MAX_OPTION_FORM_BYTES,
                )),
            )
            .route(
                "/admin-api/addon-lists/match",
                post(api::addon_media_lists::match_addon_media_list_form),
            )
            .route(
                "/admin-api/addon-lists/save",
                post(api::addon_media_lists::save_addon_media_list_form),
            )
            .route(
                "/admin-api/addon-lists/publish",
                post(api::addon_media_lists::publish_addon_media_list_form),
            )
            .route(
                "/admin-api/addon-lists/recover",
                post(api::addon_media_lists::recover_addon_media_list_publication_form),
            )
            .route(
                "/admin-api/addon-lists/reset",
                post(api::addon_media_lists::reset_addon_media_list_form),
            )
            .route(
                "/admin-api/addon-lists/reconcile",
                post(api::addon_media_lists::reconcile_addon_media_list_form),
            )
            .route(
                "/admin-api/addon-lists/confirm-removal",
                post(api::addon_media_lists::confirm_addon_media_list_removal_form),
            )
            .route(
                "/admin-api/addon-lists/test-source",
                post(api::addon_media_lists::test_addon_media_list_source_form),
            )
            .route(
                "/admin-api/addon-lists/restore-revision",
                post(api::addon_media_lists::restore_addon_media_list_revision_form),
            )
            .route(
                "/admin-api/addon-lists/{id}/publication-diagnostics",
                get(api::addon_media_lists::download_addon_media_list_publication_diagnostics),
            )
            .route(
                "/admin-api/addon-lists/items/review",
                post(api::addon_media_lists::save_addon_media_list_item_review_form),
            )
            .route(
                "/admin-api/addon-lists/delete",
                post(api::addon_media_lists::delete_addon_media_list_form),
            )
            .route(
                "/admin-api/media-sources/local/save",
                post(api::media_sources::save_local_library_form),
            )
            .route(
                "/admin-api/onboarding",
                post(api::onboarding::submit)
                    .layer(middleware::from_fn(super::form_origin::same_origin)),
            )
            .route(
                "/admin-api/media/actions/collections",
                get(api::media_actions::list_collections),
            )
            .route(
                "/admin-api/media/actions/collections/add",
                post(api::media_actions::add_to_collection),
            )
            .route(
                "/admin-api/media/actions/playlist-groups",
                get(api::media_actions::list_playlist_groups),
            )
            .route(
                "/admin-api/media/actions/playlists",
                get(api::media_actions::list_playlists),
            )
            .route(
                "/admin-api/media/actions/playlists/add",
                post(api::media_actions::add_to_playlist),
            )
            .route(
                "/admin-api/media/actions/media-info/{id}",
                get(api::media_actions::media_info),
            )
            .route(
                "/api/troubleshoot/playback/previews",
                post(api::troubleshooting::queue_preview),
            )
            .route(
                "/api/troubleshoot/playback/previews/{id}",
                get(api::troubleshooting::owned_preview_status),
            )
            .route(
                "/api/troubleshoot/playback/previews/{id}/stop",
                post(api::troubleshooting::stop_owned_preview),
            )
            .route(
                "/api/troubleshoot/playback/previews/{id}/files/{filename}",
                get(api::troubleshooting::owned_preview_file),
            )
            .route(
                "/admin-api/troubleshoot/playback/start",
                post(api::troubleshooting::start_preview_form),
            )
            .route(
                "/admin-api/troubleshoot/playback/{id}/stop",
                post(api::troubleshooting::stop_preview_form),
            )
            .route(
                "/api/troubleshoot/playback/archive",
                get(api::troubleshooting::playback_archive),
            )
            .route(
                "/api/troubleshoot/playback/log",
                get(api::troubleshooting::playback_log),
            )
            .route(
                "/api/troubleshoot/playback.m3u8",
                get(api::troubleshooting::playback_preview),
            )
            .route(
                "/api/troubleshoot/playback/sample/{media_item_id}",
                get(api::troubleshooting::playback_sample),
            )
            .route(
                "/admin-api/element-groups/{id}/export",
                get(api::element_groups::download),
            )
            .route(
                "/admin-api/teletext-elements/upload",
                post(api::teletext_elements::upload).layer(DefaultBodyLimit::max(
                    api::teletext_elements::max_upload_bytes(),
                )),
            )
            .route(
                "/admin-api/teletext-elements/{id}/replace",
                post(api::teletext_elements::replace).layer(DefaultBodyLimit::max(
                    api::teletext_elements::max_upload_bytes(),
                )),
            )
            .route(
                "/admin-api/teletext-elements/{id}/details",
                post(api::teletext_elements::save_details),
            )
            .route(
                "/admin-api/teletext-elements/{id}/fields",
                post(api::teletext_elements::save_fields),
            )
            .route(
                "/admin-api/teletext-elements/{id}/delete",
                post(api::teletext_elements::delete),
            )
            .route(
                "/admin-api/teletext-elements/{id}/download",
                get(api::teletext_elements::download),
            )
            .route(
                "/admin-api/channels/{id}/teletext-elements/save",
                post(api::teletext_elements::save_channel_link),
            )
            .route(
                "/admin-api/channels/{id}/teletext-elements/{link_id}/remove",
                post(api::teletext_elements::remove_channel_link),
            )
            .route(
                "/admin-api/watermarks/save",
                post(api::watermarks::save_watermark_form)
                    .layer(DefaultBodyLimit::max(api::watermarks::max_upload_bytes())),
            )
            .route(
                "/admin-api/watermarks/image",
                post(api::watermarks::upload_watermark_image)
                    .layer(DefaultBodyLimit::max(api::watermarks::max_upload_bytes())),
            )
            .route(
                "/artwork/watermarks/{filename}",
                get(api::watermarks::serve_watermark_image),
            )
            .route("/artwork/{id}", get(api::artwork::redirect_artwork))
            .route("/artwork/posters/{*path}", get(api::artwork::serve_poster))
            .route("/artwork/fanart/{*path}", get(api::artwork::serve_fanart))
            .route(
                "/artwork/thumbnails/{*path}",
                get(api::artwork::serve_thumbnail),
            )
            .merge(super::jukebox::routes())
            .merge(super::jukebox::viewer::routes())
            .merge(build_iptv_router(&app_state))
            .merge(build_hdhr_router(&app_state))
            .with_state(app_state);

    let mut root = Router::new()
        .merge(api_router)
        .merge(leptos_router)
        .layer(TraceLayer::new_for_http());

    #[cfg(feature = "development-routes")]
    if super::config::development_routes_enabled() {
        tracing::warn!(
            "development-only routes are enabled; do not expose this server to untrusted clients"
        );
        root = root.route("/dev/stream/bbb.ts", get(dev_stream::stream_big_buck_bunny));
    }

    if let Some(public_dir) = public_dir {
        root = root.route_service(
            "/favicon.ico",
            ServeFile::new(public_dir.join("images").join("ersatzrs.png")),
        );
    }

    // Run before tracing and routing, including unknown API paths and methods.
    root.layer(middleware::from_fn(reject_private_callback_namespace))
        .layer(middleware::from_fn_with_state(
            jukebox,
            super::jukebox::authenticate,
        ))
        .layer(middleware::from_fn_with_state(
            api_key,
            super::api_security::authenticate,
        ))
}

// Leptos also owns /ffmpeg/{id}. Keep the exact profile page shapes while
// refusing the private callback namespace before that SSR route can render it.
fn is_public_ffmpeg_profile_path(path: &str) -> bool {
    let path = path.trim_end_matches('/');
    if path == "/ffmpeg" {
        return true;
    }
    let Some(profile) = path.strip_prefix("/ffmpeg/") else {
        return false;
    };
    if profile == "profiles" {
        return true;
    }
    let profile = profile.strip_prefix("profiles/").unwrap_or(profile);
    profile == "add" || profile.parse::<i64>().is_ok()
}

async fn reject_private_callback_namespace(request: Request, next: middleware::Next) -> Response {
    let path = request.uri().path();
    if path.starts_with("/ffmpeg/") && !is_public_ffmpeg_profile_path(path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    next.run(request).await
}

fn web_routes(development_routes_enabled: bool) -> Vec<leptos_axum::AxumRouteListing> {
    let mut routes = generate_route_list(App);
    if !development_routes_enabled {
        routes.retain(|route| route.path() != "/dev/components");
    }
    routes
}

/// Public transport routes only; management and private callbacks are absent.
pub(crate) fn build_streaming_app(app_state: AppState) -> Router {
    build_iptv_router(&app_state)
        .merge(super::jukebox::viewer::routes())
        .merge(build_hdhr_router(&app_state))
        .with_state(app_state)
        .layer(TraceLayer::new_for_http())
}

fn build_hdhr_router(app_state: &AppState) -> Router<AppState> {
    Router::new()
        .route("/discover.json", get(hdhr::get_discover_json))
        .route("/device.xml", get(hdhr::get_device_xml))
        .route("/lineup_status.json", get(hdhr::get_lineup_status_json))
        .route("/lineup.json", get(hdhr::get_lineup_json))
        .route_layer(middleware::from_fn_with_state(
            app_state.clone(),
            iptv::require_streaming_available,
        ))
}

fn build_iptv_router(app_state: &AppState) -> Router<AppState> {
    Router::new()
        .route(
            "/iptv/artwork/posters/{*path}",
            get(api::artwork::serve_poster),
        )
        .route(
            "/iptv/artwork/thumbnails/{*path}",
            get(api::artwork::serve_thumbnail),
        )
        .route("/iptv/channels.m3u", get(iptv::playlist::get_channels_m3u))
        .route("/iptv/xmltv.xml", get(iptv::guide::get_xmltv_xml))
        .route("/iptv/logos/gen", get(iptv::logos::get_generated_logo))
        .route(
            "/iptv/logos/{filename}",
            get(api::channels::serve_channel_logo),
        )
        .route(
            "/iptv/preview/{channel_number}/master.m3u8",
            get(iptv::hls::get_preview_master_playlist),
        )
        .route(
            "/iptv/preview/{channel_number}/hls.m3u8",
            get(iptv::hls::get_preview_session_playlist),
        )
        .route(
            "/iptv/preview/{channel_number}/live_sub.m3u8",
            get(iptv::next_subtitles::get_preview_playlist),
        )
        .route(
            "/iptv/preview/{channel_number}/{filename}",
            get(iptv::hls::get_preview_session_segment),
        )
        .route("/iptv/channel/{file}", get(iptv::dispatch_channel_request))
        .route(
            "/iptv/hdhr/channel/{file}",
            get(iptv::stream::get_hdhr_channel),
        )
        .route(
            "/iptv/session/{channel_number}/hls.m3u8",
            get(iptv::hls::get_session_playlist),
        )
        .route(
            "/iptv/session/{channel_number}/live_sub.m3u8",
            get(iptv::next_subtitles::get_playlist),
        )
        .route(
            "/iptv/session/{channel_number}/{filename}",
            get(iptv::hls::get_session_segment),
        )
        .route(
            "/iptv/hls-direct/{file}",
            get(iptv::hls::get_hls_direct_stream),
        )
        .route_layer(middleware::from_fn_with_state(
            app_state.clone(),
            iptv::require_streaming_available,
        ))
}

/// Callback routes served only by the host's private loopback listener.
pub(crate) fn build_internal_app(app_state: AppState) -> Router {
    Router::new()
        .route(
            "/ffmpeg/external-media/{source}/{expires}",
            get(iptv::next_media::get_external_media),
        )
        .route(
            "/ffmpeg/next-fallback/{channel}/{start}/{finish}",
            get(iptv::next_media::get_fallback),
        )
        .route(
            "/ffmpeg/next-credits/{channel}/{item}/{media}/{in_point}/{out_point}",
            get(iptv::next_media::get_credits),
        )
        .route(
            "/ffmpeg/next-prepared/{instance}/{transfer}",
            get(iptv::next_media::get_prepared),
        )
        .route(
            "/ffmpeg/next-caption/{grant}/{signature}",
            get(iptv::next_media::get_caption),
        )
        .route(
            "/ffmpeg/next-source/{instance}/{source}",
            get(iptv::next_source::get_source),
        )
        .route("/ffmpeg/next-canvas", get(iptv::next_canvas::get_canvas))
        .route(
            "/ffmpeg/next-song-background",
            get(iptv::next_song_background::get_song_background),
        )
        .route(
            "/ffmpeg/next-item/{channel}/{item}/{digest}/{audio}",
            get(iptv::next_media::get_item),
        )
        .route(
            "/ffmpeg/next-media/{item}/{version}/{file}",
            get(iptv::next_media::get_media),
        )
        .route(
            "/ffmpeg/concat/{channel_number}",
            get(iptv::get_concat_playlist),
        )
        .route(
            "/ffmpeg/stream/{channel_number}",
            get(iptv::get_internal_stream),
        )
        .route_layer(middleware::from_fn(super::listeners::require_loopback))
        .with_state(app_state)
}

#[cfg(test)]
#[path = "router_boundary_tests.rs"]
mod boundary_tests;

#[cfg(test)]
mod tests {
    use super::web_routes;

    #[tokio::test(flavor = "current_thread")]
    async fn component_gallery_registration_follows_development_opt_in() {
        tokio::task::LocalSet::new()
            .run_until(async {
                assert!(!web_routes(false)
                    .iter()
                    .any(|route| route.path() == "/dev/components"));
                assert!(web_routes(true)
                    .iter()
                    .any(|route| route.path() == "/dev/components"));
            })
            .await;
    }
}
