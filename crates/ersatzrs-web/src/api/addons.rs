pub mod file_review;

use crate::{
    admin::{
        i18n::{upload_error_text, UiLanguage},
        server_fns::settings::load_ui_language_for_api,
    },
    host::state::AppState,
};
use axum::{
    body::Body,
    extract::{Form, Multipart, Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use serde::Deserialize;
use serde_json::json;

pub const MAX_ADDON_UPLOAD_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct RemoveAddonRepositoryForm {
    repository_id: String,
}

#[derive(Debug, Deserialize)]
pub struct OfficialSourceForm {
    action: ersatzrs_app::ports::OfficialSourceAction,
    expected_owner: String,
}

#[derive(Debug, Deserialize)]
pub struct OfficialSourcePolicyForm {
    expected_owner: String,
    #[serde(default)]
    automatic: bool,
}

pub async fn save_official_source_policy(
    State(state): State<AppState>,
    Form(input): Form<OfficialSourcePolicyForm>,
) -> Redirect {
    apply_official_action(
        &state,
        ersatzrs_app::ports::OfficialSourceAction::SetAutomatic(input.automatic),
        &input.expected_owner,
    )
    .await
}

pub async fn change_official_source(
    State(state): State<AppState>,
    Form(input): Form<OfficialSourceForm>,
) -> Redirect {
    apply_official_action(&state, input.action, &input.expected_owner).await
}

async fn apply_official_action(
    state: &AppState,
    action: ersatzrs_app::ports::OfficialSourceAction,
    expected_owner: &str,
) -> Redirect {
    use ersatzrs_app::ports::{OfficialSourceAction, OfficialSourceChangeError};

    let result = match state
        .application
        .change_official_addon_source(action, expected_owner)
        .await
    {
        Ok(()) if matches!(action, OfficialSourceAction::CheckNow) => "requested",
        Ok(()) => "saved",
        Err(OfficialSourceChangeError::Changed) => "changed",
        Err(OfficialSourceChangeError::Conflict) => "conflict",
        Err(OfficialSourceChangeError::Unavailable(error)) => {
            tracing::warn!(%error, "could not change the official add-on source");
            "unavailable"
        }
    };
    Redirect::to(&format!(
        "/settings/addons?view=sources&official={result}#official-source"
    ))
}

pub async fn upload_addon_package(State(state): State<AppState>, multipart: Multipart) -> Response {
    let language = error_language(&state).await;
    let bytes = match read_single_file(multipart, MAX_ADDON_UPLOAD_BYTES, language).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    match state.application.install_addon_from_package(bytes).await {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(error) => api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            upload_error_text(language, &error.to_string()),
        ),
    }
}

pub async fn upload_repository_bundle(
    State(state): State<AppState>,
    multipart: Multipart,
) -> Response {
    let language = error_language(&state).await;
    let bytes = match read_single_file(
        multipart,
        file_review::MAX_REPOSITORY_UPLOAD_BYTES,
        language,
    )
    .await
    {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    match state
        .application
        .install_addon_repository_bundle(bytes)
        .await
    {
        Ok(repository) => Json(json!({"ok": true, "repository": repository})).into_response(),
        Err(error) => api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            upload_error_text(language, &error.to_string()),
        ),
    }
}

pub async fn remove_repository_bundle(
    State(state): State<AppState>,
    Form(input): Form<RemoveAddonRepositoryForm>,
) -> Redirect {
    match state
        .application
        .remove_addon_repository(input.repository_id.clone())
        .await
    {
        Ok(()) => {
            Redirect::to("/settings/addons?view=sources&sources_result=removed#install-from-file")
        }
        Err(error) => {
            tracing::error!(
                %error,
                repository_id = %input.repository_id,
                "failed to remove add-on repository bundle from HTML form"
            );
            Redirect::to(
                "/settings/addons?view=sources&sources_result=unavailable#install-from-file",
            )
        }
    }
}

pub async fn installed_icon(
    State(state): State<AppState>,
    Path(addon_id): Path<String>,
) -> Response {
    let icon = match state.application.addon_installed_icon(addon_id).await {
        Ok(Some(icon)) => icon,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(error) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    icon_response(icon)
}

pub async fn source_icon(
    State(state): State<AppState>,
    Path((source_id, addon_id)): Path<(String, String)>,
) -> Response {
    let icon = match state
        .application
        .addon_source_icon(source_id, addon_id)
        .await
    {
        Ok(Some(icon)) => icon,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(error) => return api_error(StatusCode::CONFLICT, error.to_string()),
    };
    icon_response(icon)
}

fn icon_response(icon: ersatzrs_app::AddonIconRead) -> Response {
    let Ok(content_type) = header::HeaderValue::from_str(&icon.content_type) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, content_type),
            (
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("private, max-age=3600"),
            ),
        ],
        Body::from(icon.bytes),
    )
        .into_response()
}

#[allow(clippy::result_large_err)] // An axum `Response` is the idiomatic handler error here.
async fn read_single_file(
    mut multipart: Multipart,
    limit: usize,
    language: UiLanguage,
) -> Result<Vec<u8>, Response> {
    let field = multipart
        .next_field()
        .await
        .map_err(|error| api_error(StatusCode::BAD_REQUEST, error.to_string()))?
        .ok_or_else(|| {
            api_error(
                StatusCode::BAD_REQUEST,
                upload_error_text(language, "No file field"),
            )
        })?;
    let bytes = field
        .bytes()
        .await
        .map_err(|error| api_error(StatusCode::BAD_REQUEST, error.to_string()))?;
    if bytes.is_empty() {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            upload_error_text(language, "No file field"),
        ));
    }
    if bytes.len() > limit {
        return Err(api_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            upload_error_text(language, "Upload exceeds maximum allowed size"),
        ));
    }
    Ok(bytes.to_vec())
}

fn api_error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({"error": message.into()}))).into_response()
}

async fn error_language(state: &AppState) -> UiLanguage {
    match load_ui_language_for_api(state.application.ports().admin_settings()).await {
        Ok(language) => language,
        Err(error) => {
            tracing::warn!(%error, "failed to load UI language for add-on upload API error");
            UiLanguage::English
        }
    }
}
