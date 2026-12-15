//! SSR reads for ordinary admin form navigation.
use crate::admin::i18n::{tr, use_i18n, TextKey};
use crate::admin::pages::channels::jukebox::RequestRows;
use crate::admin::pages::channels::jukebox::{codes, cooldowns, ChannelDesk, Published, Workspace};
use crate::host::state::AppState;
use ersatzrs_core::repositories::{
    jukebox::{JukeboxRepository, RequestActor, RequestQuery},
    ChannelRepository, CollectionRepository, MetadataRepository, RepositoryError,
};
use ersatzrs_infra::{addons, jukebox_viewer as viewer};
use ersatzrs_time::Utc;
use leptos::prelude::*;
use std::collections::BTreeMap;

fn read<T>(
    future: impl std::future::Future<Output = Result<T, Box<dyn std::error::Error + Send + Sync>>>,
) -> Result<T, String> {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(future)).map_err(
        |error| {
            tracing::warn!(%error,"could not load jukebox administration");
            tr(TextKey::RequestFailed).to_owned()
        },
    )
}

pub(crate) fn workspace(
    selected: Option<i64>,
    search: Option<String>,
) -> Result<Workspace, String> {
    let state = expect_context::<AppState>();
    let language = use_i18n();
    read(async {
        let collections = state
            .repositories
            .collection
            .list_admin("", 0, u32::MAX)
            .await?
            .0
            .into_iter()
            .map(|r| (r.id, r.name))
            .collect();
        let channels = state
            .repositories
            .channel
            .list_number_rows()
            .await?
            .into_iter()
            .map(|r| (r.id, format!("{} · {}", r.number, r.name)))
            .collect();
        let addons = addons::list_installed_addons(&state.pool)
            .await?
            .into_iter()
            .filter(|a| {
                a.enabled
                    && a.manifest
                        .has_capability(ersatzrs_addon_contract::CAPABILITY_JUKEBOX_VIEWER_V1)
            })
            .map(|a| {
                let name = crate::admin::i18n::manifest_text(&a.manifest.name, language)
                    .unwrap_or_default()
                    .to_owned();
                (a.addon_id, name)
            })
            .collect();
        let published = viewer::list_collections(&state.pool)
            .await?
            .into_iter()
            .map(|c| Published {
                id: c.collection_id,
                addon: c.addon_id,
                count: c.code_count,
                channels: c.channels,
            })
            .collect();
        let edition = if let Some(id) = selected {
            if let Some(doc) = viewer::collection_catalog(&state.pool, id).await? {
                let ranges = viewer::code_islands(&state.pool, id)
                    .await?
                    .into_iter()
                    .map(|r| (r.name, r.first, r.last))
                    .collect();
                let policy = ersatzrs_infra::jukebox_cooldowns::for_editor(&state.pool, id).await?;
                Some(codes::Edition {
                    cooldowns: cooldowns::Editor::from_policy(&policy),
                    generation: doc.generation,
                    clips: doc
                        .entries
                        .into_iter()
                        .map(|e| (e.media_item_id, e.code, e.title, e.artist))
                        .collect(),
                    ranges,
                })
            } else {
                None
            }
        } else {
            None
        };
        let repertoire = preview(&state.pool, selected).await?;
        let candidates = if let (Some(_), Some(term)) = (selected, search) {
            crate::admin::server_fns::media_browser::list_music_videos(term, 0, 30, false)
                .await
                .map_err(|_| std::io::Error::other("Could not search music videos"))?
                .0
                .into_iter()
                .map(|r| (r.id, r.title, r.subtitle.unwrap_or_default()))
                .collect()
        } else {
            Vec::new()
        };
        Ok(Workspace {
            prepared: viewer::unpublished_collections(&state.pool).await?,
            candidates,
            repertoire,
            collections,
            channels,
            addons,
            published,
            edition,
        })
    })
}

async fn preview(
    pool: &ersatzrs_infra::db::DbPool,
    selected: Option<i64>,
) -> Result<crate::admin::pages::channels::jukebox::ResultPreview, viewer::ViewerError> {
    let Some(id) = selected else { return Ok(None) };
    match viewer::preview_repertoire(pool, id).await {
        Ok(videos) => Ok(Some(
            videos
                .into_iter()
                .map(|v| (v.media_item_id, v.title, v.artist))
                .collect(),
        )),
        Err(viewer::ViewerError::Invalid(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Request-page theme choices as (`addon_id:key`, label).
async fn theme_options(
    language: crate::admin::i18n::UiLanguage,
    pool: &ersatzrs_infra::db::DbPool,
) -> Result<Vec<(String, String)>, viewer::ViewerError> {
    Ok(viewer::request_themes(pool)
        .await?
        .into_iter()
        .map(|t| {
            (
                format!("{}:{}", t.addon_id, t.key),
                format!(
                    "{} ({})",
                    t.name,
                    crate::admin::i18n::manifest_text(&t.addon_names, language)
                        .unwrap_or(&t.addon_id)
                ),
            )
        })
        .collect())
}

fn selected_theme(binding: &viewer::ViewerBinding) -> Option<String> {
    Some(format!(
        "{}:{}",
        binding.request_theme_addon_id.as_deref()?,
        binding.request_theme_key.as_deref()?
    ))
}

async fn request_rows(
    state: &AppState,
    id: i64,
    after: i64,
) -> Result<(RequestRows, RequestRows), Box<dyn std::error::Error + Send + Sync>> {
    let now = Utc::now();
    let mut rows = state
        .repositories
        .jukebox
        .requests(
            id,
            RequestActor::Operator,
            RequestQuery::ActiveAfter(after),
            now,
        )
        .await?;
    let active = rows.len();
    if after == 0 {
        rows.extend(
            state
                .repositories
                .jukebox
                .requests(
                    id,
                    RequestActor::Operator,
                    RequestQuery::RecentFinished,
                    now,
                )
                .await?,
        );
    }
    let mut requests = Vec::with_capacity(rows.len());
    let mut names = BTreeMap::new();
    for row in rows {
        let title = if let Some(title) = names.get(&row.media_item_id) {
            String::clone(title)
        } else {
            let title = match state
                .repositories
                .metadata
                .get_music_video_metadata(row.media_item_id)
                .await
            {
                Ok(m) => m.metadata.title,
                Err(RepositoryError::NotFound { .. }) => format!("#{}", row.media_item_id),
                Err(error) => return Err(error.into()),
            };
            names.insert(row.media_item_id, title.clone());
            title
        };
        requests.push((row.id, title, row.state));
    }
    let recent = requests.split_off(active);
    Ok((requests, recent))
}

pub(crate) fn channel(id: i64, after: i64) -> Result<Option<ChannelDesk>, String> {
    let language = use_i18n();
    let state = expect_context::<AppState>();
    let authority = use_context::<axum::http::request::Parts>().and_then(|p| {
        p.headers
            .get(axum::http::header::HOST)?
            .to_str()
            .ok()?
            .parse::<axum::http::uri::Authority>()
            .ok()
    });
    read(async {
        let settings = match state.repositories.channel.get_with_profile(id).await {
            Ok(settings) => settings,
            Err(RepositoryError::NotFound { .. }) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let names = state
            .repositories
            .collection
            .list_admin("", 0, u32::MAX)
            .await?
            .0
            .into_iter()
            .map(|r| (r.id, r.name))
            .collect::<BTreeMap<_, _>>();
        let mut collections = viewer::list_collections(&state.pool)
            .await?
            .into_iter()
            .filter_map(|c| {
                names
                    .get(&c.collection_id)
                    .map(|name| (c.collection_id, name.clone()))
            })
            .collect::<Vec<_>>();
        collections.sort_by(|a, b| a.1.cmp(&b.1));
        let binding = viewer::binding(&state.pool, id).await?;
        let viewer_url = if binding.is_some() && viewer::viewer_available(&state.pool, id).await? {
            let path = format!("/jukebox/watch/{id}");
            let separate = crate::host::config::streaming_listen_addr().ok().flatten();
            let url = match (separate, state.streaming_http_addr.get(), authority) {
                (Some(bind), Some(actual), Some(_)) if !bind.ip().is_unspecified() => format!(
                    "http://{}{path}",
                    std::net::SocketAddr::new(bind.ip(), actual.port())
                ),
                (Some(_), Some(actual), Some(host)) => {
                    format!("http://{}:{}{path}", host.host(), actual.port())
                }
                _ => path,
            };
            Some(url)
        } else {
            None
        };
        let (requests, recent) = request_rows(&state, id, after).await?;
        Ok(Some(ChannelDesk {
            recent,
            show_request_qr: binding.as_ref().is_some_and(|b| b.show_request_qr),
            themes: theme_options(language, &state.pool).await?,
            theme: binding.as_ref().and_then(selected_theme),
            request_graphic_id: binding.as_ref().and_then(|b| b.request_graphic_id),
            alerts: viewer::catalogue_graphics(&state.pool, true).await?,
            graphic_id: binding.as_ref().and_then(|b| b.catalogue_graphic_id),
            graphics: viewer::catalogue_graphics(&state.pool, false).await?,
            name: settings.name,
            collections,
            current: binding.as_ref().map(|b| b.collection_id),
            automatic: binding.is_some_and(|b| b.automatic_approval),
            viewer_url,
            requests,
        }))
    })
}
