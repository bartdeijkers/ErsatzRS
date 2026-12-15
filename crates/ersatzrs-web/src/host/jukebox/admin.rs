//! Same-origin browser forms on the management listener.
mod cooldowns;

use super::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    middleware::from_fn,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Form, Router,
};
use ersatzrs_core::repositories::jukebox::SystemJukeboxClock;
use ersatzrs_domain::jukebox::Review;
use ersatzrs_infra::jukebox_viewer::{self as viewer, ViewerError};
use serde::Deserialize;

const BULK_FORM_BYTES: usize = 32 * 1024;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/admin-api/collections/jukebox/channel",
            get(select_channel),
        )
        .route(
            "/admin-api/collections/jukebox/renumber",
            post(renumber).layer(axum::extract::DefaultBodyLimit::max(BULK_FORM_BYTES)),
        )
        .route(
            "/admin-api/collections/jukebox/island/save",
            post(save_island),
        )
        .route(
            "/admin-api/collections/jukebox/island/delete",
            post(delete_island),
        )
        .route(
            "/admin-api/collections/jukebox/cooldowns",
            post(cooldowns::save_collection),
        )
        .route(
            "/admin-api/collections/jukebox/item-cooldown",
            post(cooldowns::save_item),
        )
        .route(
            "/admin-api/collections/jukebox/create",
            post(create_collection),
        )
        .route(
            "/admin-api/collections/jukebox/prepare",
            post(prepare_collection),
        )
        .route("/admin-api/collections/jukebox/publish", post(publish))
        .route("/admin-api/collections/jukebox/member", post(change_member))
        .route("/admin-api/channels/{id}/jukebox/save", post(save))
        .route("/admin-api/channels/{id}/jukebox/disable", post(disable))
        .route("/admin-api/channels/{id}/jukebox/moderate", post(moderate))
        .route_layer(from_fn(crate::host::form_origin::same_origin))
}

#[derive(Deserialize)]
struct Member {
    collection_id: i64,
    media_id: i64,
    operation: String,
}

async fn change_member(State(state): State<AppState>, Form(input): Form<Member>) -> Response {
    let id = input.collection_id;
    let change = ersatzrs_app::commands::ChangeCollectionItem {
        collection_id: id,
        media_item_id: input.media_id,
    };
    let result = match input.operation.as_str() {
        "add" => state.application.add_default_collection_item(change).await,
        "remove" => state.application.remove_collection_item(change).await,
        _ => return StatusCode::BAD_REQUEST.into_response(),
    };
    let code = if result.is_ok() { "saved" } else { "invalid" };
    Redirect::to(&format!(
        "/collections/jukebox?collection_id={id}&tab=content&result={code}"
    ))
    .into_response()
}

#[derive(Deserialize)]
struct NewRepertoire {
    name: String,
}

async fn create_collection(
    State(state): State<AppState>,
    Form(input): Form<NewRepertoire>,
) -> Redirect {
    let saved = state
        .application
        .save_collection(ersatzrs_app::commands::SaveCollection {
            id: 0,
            name: input.name,
            prepare_jukebox: true,
        })
        .await;
    match saved {
        Ok(id) => Redirect::to(&format!("/media/collections/{id}")),
        Err(_) => Redirect::to("/collections/jukebox?result=invalid"),
    }
}

#[derive(Deserialize)]
struct Repertoire {
    collection_id: i64,
}

async fn prepare_collection(
    State(state): State<AppState>,
    Form(input): Form<Repertoire>,
) -> Redirect {
    let id = input.collection_id;
    match viewer::prepare_collection(&state.pool, id).await {
        Ok(()) => Redirect::to(&format!("/media/collections/{id}")),
        Err(error) => Redirect::to(&format!(
            "/collections/jukebox?result={}",
            outcome(Err(error))
        )),
    }
}

#[derive(Deserialize)]
struct Publication {
    collection_id: i64,
    addon_id: String,
}
#[derive(Deserialize)]
struct Configuration {
    #[serde(default)]
    show_request_qr: bool,
    catalogue_graphic_id: Option<i64>,
    request_graphic_id: Option<i64>,
    #[serde(default)]
    request_theme: String,
    collection_id: i64,
    #[serde(default)]
    automatic_approval: bool,
}
#[derive(Deserialize)]
struct Moderation {
    request_id: i64,
    decision: String,
    #[serde(default)]
    after: i64,
}

fn outcome(result: Result<(), ViewerError>) -> &'static str {
    match result {
        Ok(()) => "saved",
        Err(ViewerError::Invalid(reason)) if reason.contains("999") => "full",
        Err(ViewerError::Invalid(reason)) if reason.contains("encoding profile") => "encoding",
        Err(ViewerError::Invalid(reason)) if reason.contains("Next worker") => "worker",
        Err(ViewerError::Invalid(reason)) if reason.starts_with("Publish the collection") => {
            "unavailable"
        }
        Err(ViewerError::Occupied) => "occupied",
        Err(ViewerError::Range) => "range",
        Err(ViewerError::Changed) => "changed",
        Err(ViewerError::Invalid(_)) => "invalid",
        Err(error) => {
            tracing::warn!(%error, "jukebox configuration failed");
            "unavailable"
        }
    }
}

async fn publish(State(state): State<AppState>, Form(input): Form<Publication>) -> Redirect {
    let code = outcome(
        viewer::publish_collection(&state.pool, input.collection_id, &input.addon_id).await,
    );
    Redirect::to(&format!(
        "/collections/jukebox?collection_id={}&result={code}",
        input.collection_id
    ))
}

async fn save(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(input): Form<Configuration>,
) -> Redirect {
    let result = async {
        let collection = viewer::list_collections(&state.pool)
            .await?
            .into_iter()
            .find(|c| c.collection_id == input.collection_id)
            .ok_or(ViewerError::Unavailable)?;
        viewer::bind_graphic(
            &state.pool,
            id,
            input.collection_id,
            &collection.addon_id,
            input.automatic_approval,
            viewer::ChannelGraphics {
                catalogue: input.catalogue_graphic_id.filter(|id| *id != 0),
                request: input.request_graphic_id.filter(|id| *id != 0),
                show_request_qr: input.show_request_qr,
                request_theme: input
                    .request_theme
                    .split_once(':')
                    .map(|(addon, key)| (addon.to_owned(), key.to_owned())),
            },
        )
        .await
    }
    .await;
    Redirect::to(&format!(
        "/channels/{id}/jukebox?collection_id={}&result={}",
        input.collection_id,
        outcome(result)
    ))
}

async fn disable(State(state): State<AppState>, Path(id): Path<i64>) -> Redirect {
    Redirect::to(&format!(
        "/channels/{id}/jukebox?result={}",
        outcome(viewer::unbind(&state.pool, id).await)
    ))
}

async fn moderate(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(input): Form<Moderation>,
) -> Response {
    let review = match input.decision.as_str() {
        "approve" => Review::Approve,
        "reject" => Review::Reject,
        "cancel" => Review::Cancel,
        _ => return StatusCode::BAD_REQUEST.into_response(),
    };
    let code = match ersatzrs_app::jukebox::moderate(
        &state.repositories.jukebox,
        &SystemJukeboxClock,
        id,
        input.request_id,
        review,
    )
    .await
    {
        Ok(request) => {
            super::schedule_accepted(&state, &request).await;
            "saved"
        }
        Err(ersatzrs_core::repositories::RepositoryError::Conflict(_)) => "stale",
        Err(_) => "unavailable",
    };
    Redirect::to(&format!(
        "/channels/{id}/jukebox?after={}&result={code}",
        input.after.max(0)
    ))
    .into_response()
}

#[derive(Deserialize)]
struct Destination {
    channel_id: i64,
    collection_id: i64,
}

async fn select_channel(Query(target): Query<Destination>) -> Redirect {
    Redirect::to(&format!(
        "/channels/{}/jukebox?collection_id={}",
        target.channel_id, target.collection_id
    ))
}

fn return_to_codes(id: i64, result: Result<(), ViewerError>) -> Redirect {
    Redirect::to(&format!(
        "/collections/jukebox?collection_id={id}&result={}#clip-codes",
        outcome(result)
    ))
}

#[derive(Deserialize)]
struct Reservation {
    collection_id: i64,
    generation: String,
    name: String,
    first: u16,
    last: u16,
}
async fn save_island(State(state): State<AppState>, Form(input): Form<Reservation>) -> Redirect {
    let range = viewer::CodeIsland {
        name: input.name,
        first: input.first,
        last: input.last,
    };
    return_to_codes(
        input.collection_id,
        viewer::save_island(&state.pool, input.collection_id, &input.generation, range).await,
    )
}
#[derive(Deserialize)]
struct Release {
    collection_id: i64,
    generation: String,
    first: u16,
}
async fn delete_island(State(state): State<AppState>, Form(input): Form<Release>) -> Redirect {
    return_to_codes(
        input.collection_id,
        viewer::delete_island(
            &state.pool,
            input.collection_id,
            &input.generation,
            input.first,
        )
        .await,
    )
}

async fn renumber(
    State(state): State<AppState>,
    Form(fields): Form<Vec<(String, String)>>,
) -> Response {
    // Successful controls appear in document order, independent of click order.
    let get = |key: &str| {
        fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    let Some(id) = get("collection_id").and_then(|s| s.parse::<i64>().ok()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if let Some(raw) = get("draft") {
        let (Some(generation), Some(changes), Some(focus), 4) = (
            get("generation"),
            parse_pairs(raw),
            get("focus")
                .and_then(|v| v.parse::<u16>().ok())
                .filter(|n| (1..=999).contains(n)),
            fields.len(),
        ) else {
            return return_to_codes(id, Err(ViewerError::Invalid("Invalid code draft")))
                .into_response();
        };
        let result = viewer::apply_code_draft(&state.pool, id, generation, &changes).await;
        return Redirect::to(&format!(
            "/collections/jukebox?collection_id={id}&result={}&focus={focus:03}#clip-codes",
            outcome(result)
        ))
        .into_response();
    }
    if let Some(raw) = get("moves") {
        let invalid = || {
            Redirect::to(&format!(
                "/collections/jukebox?collection_id={id}&result=invalid-moves#clip-codes"
            ))
            .into_response()
        };
        let (Some(generation), Some(moves), 3) = (get("generation"), code_moves(raw), fields.len())
        else {
            return invalid();
        };
        let result = viewer::rearrange_codes(&state.pool, id, generation, &moves).await;
        if matches!(result, Err(ViewerError::Invalid(_))) {
            return invalid();
        }
        return return_to_codes(id, result).into_response();
    }
    let ids = selected_media_ids(&fields);
    let (Some(generation), Some(start), Some(ids)) = (
        get("generation"),
        get("start").and_then(|s| s.parse().ok()),
        ids,
    ) else {
        return return_to_codes(id, Err(ViewerError::Invalid("Invalid selection"))).into_response();
    };
    let result = match (get("swap"), ids.as_slice()) {
        (None, _) => viewer::renumber(&state.pool, id, generation, &ids, start).await,
        (Some("true"), [media_id]) => {
            viewer::swap_codes(&state.pool, id, generation, *media_id, start).await
        }
        _ => Err(ViewerError::Invalid("Swapping requires one selected clip")),
    };
    return_to_codes(id, result).into_response()
}

fn code_moves(raw: &str) -> Option<Vec<(u16, u16)>> {
    parse_pairs(raw).filter(|moves| moves.len() >= 2)
}

fn parse_pairs(raw: &str) -> Option<Vec<(u16, u16)>> {
    let code = |s: &str| {
        if !(1..=3).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse::<u16>().ok().filter(|n| *n > 0)
    };
    let mut moves = Vec::new();
    for row in raw.trim().lines() {
        let mut cols = row.split_ascii_whitespace();
        let pair = (code(cols.next()?)?, code(cols.next()?)?);
        if cols.next().is_some() || moves.len() == 999 {
            return None;
        }
        moves.push(pair);
    }
    (!moves.is_empty()).then_some(moves)
}

fn selected_media_ids(fields: &[(String, String)]) -> Option<Vec<i64>> {
    let ids = fields
        .iter()
        .filter(|(key, _)| key == "media_id")
        .take(1000)
        .map(|(_, value)| value.parse::<i64>().ok().filter(|id| *id > 0))
        .collect::<Option<Vec<_>>>()?;
    (1..=999).contains(&ids.len()).then_some(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, extract::DefaultBodyLimit, http::Request};
    use tower::ServiceExt as _;

    #[test]
    fn pasted_code_moves_accept_two_spreadsheet_columns_and_bound_the_batch() {
        assert_eq!(
            code_moves("001\t002\r\n2 1\r\n"),
            Some(vec![(1, 2), (2, 1)])
        );
        for bad in [
            "",
            "001 002",
            "001 002\n002",
            "1 2\n2 1 3",
            "001 000\n000 001",
            "+1 2\n2 1",
            "1 1000\n1000 1",
        ] {
            assert!(code_moves(bad).is_none());
        }
        let batch = (1..=999)
            .map(|from| format!("{from:03}\t{:03}", 1000 - from))
            .collect::<Vec<_>>()
            .join("\r\n");
        assert_eq!(code_moves(&batch).unwrap().len(), 999);
        assert!(urlencoding::encode(&batch).len() + 128 < BULK_FORM_BYTES);
        assert!(code_moves(&format!("{batch}\n1 2")).is_none());
    }

    #[tokio::test]
    async fn jukebox_numbering_forms_accept_all_999_full_width_ids_in_browser_order() {
        let ids = (0..999).map(|offset| i64::MAX - offset).collect::<Vec<_>>();
        let mut body =
            "collection_id=12&generation=01234567-89ab-cdef-0123-456789abcdef&start=1".to_owned();
        for id in &ids {
            use std::fmt::Write as _;
            write!(&mut body, "&media_id={id}").unwrap();
        }
        assert!(body.len() > 16 * 1024 && body.len() <= BULK_FORM_BYTES);
        let app = Router::new()
            .route(
                "/",
                post(
                    move |Form(fields): Form<Vec<(String, String)>>| async move {
                        assert_eq!(selected_media_ids(&fields), Some(ids));
                    },
                )
                .layer(DefaultBodyLimit::max(BULK_FORM_BYTES)),
            )
            .layer(DefaultBodyLimit::max(16 * 1024));
        let response = app
            .oneshot(
                Request::post("/")
                    .header(
                        axum::http::header::CONTENT_TYPE,
                        "application/x-www-form-urlencoded",
                    )
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[test]
    fn jukebox_numbering_forms_reject_partial_or_oversized_selections() {
        let mut fields = vec![("media_id".to_owned(), "42".to_owned()); 999];
        fields.push(("media_id".into(), "9".into()));
        assert!(selected_media_ids(&fields).is_none());
        fields.truncate(2);
        fields[1].1 = "invalid".to_owned();
        assert!(selected_media_ids(&fields).is_none());
        fields[1].1 = "-1".to_owned();
        assert!(selected_media_ids(&fields).is_none());
    }
}
