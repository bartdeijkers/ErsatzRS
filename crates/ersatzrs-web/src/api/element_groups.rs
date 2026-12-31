//! Download the exact reviewed group definition without channel-specific data.

use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use crate::{
    admin::i18n::{text, TextKey},
    host::state::AppState,
};

#[derive(Deserialize)]
pub struct ExportQuery {
    #[serde(default)]
    token: String,
}

pub async fn download(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<ExportQuery>,
) -> Response {
    use ersatzrs_core::repositories::RepositoryError;
    let result = async {
        state
            .application
            .ports()
            .element_groups()?
            .export(id, &query.token)
            .await
    }
    .await;
    match result {
        Ok(bundle) => {
            let name = urlencoding::encode(&bundle.filename);
            ([
                (header::CONTENT_TYPE, "application/zip".to_owned()),
                (header::CONTENT_DISPOSITION, format!("attachment; filename=\"element-group-{id}.zip\"; filename*=UTF-8''{name}")),
                (header::CACHE_CONTROL, "private, no-store".to_owned()),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
            ],bundle.bytes).into_response()
        }
        Err(error) => {
            let lang = crate::admin::i18n::load_language_initial_for_state(&state);
            let (status, key) = match error {
                RepositoryError::Conflict(_) | RepositoryError::NotFound { .. } => {
                    (StatusCode::CONFLICT, TextKey::ElementGroupStale)
                }
                _ => (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    TextKey::ElementGroupExportUnavailable,
                ),
            };
            (
                status,
                [(header::CACHE_CONTROL, "no-store")],
                text(lang, key),
            )
                .into_response()
        }
    }
}
