//! Admin-only bridge to the reviewed element group store.

pub use ersatzrs_domain::element_groups::*;
use leptos::prelude::*;

#[cfg(feature = "ssr")]
async fn response<T>(
    state: &crate::host::state::AppState,
    result: ersatzrs_core::repositories::Result<T>,
) -> Result<T, ServerFnError> {
    use crate::admin::i18n::{text, TextKey};
    use ersatzrs_core::repositories::RepositoryError;

    let error = match result {
        Ok(value) => return Ok(value),
        Err(error) => error,
    };
    let key = match error {
        RepositoryError::Validation { message, .. } => match message.as_str() {
            "duplicate-group" => TextKey::ElementGroupDuplicate,
            "duplicate-page" => TextKey::ElementGroupDuplicatePage,
            "no-free-page" => TextKey::ElementGroupNoFreePage,
            _ => TextKey::ElementGroupInvalid,
        },
        RepositoryError::Conflict(_) | RepositoryError::NotFound { .. } => {
            TextKey::ElementGroupStale
        }
        _ => TextKey::ElementGroupUnavailable,
    };
    let language =
        super::settings::load_ui_language_for_api(state.application.ports().admin_settings())
            .await?;
    Err(ServerFnError::new(text(language, key)))
}

#[server(prefix = "/admin-api")]
pub async fn load_element_groups() -> Result<GroupCatalog, ServerFnError> {
    let state = expect_context::<crate::host::state::AppState>();
    let result = async { state.application.ports().element_groups()?.catalog().await }.await;
    response(&state, result).await
}

#[server(prefix = "/admin-api", input = leptos::server_fn::codec::Json)]
pub async fn review_element_group(draft: GroupDraft) -> Result<GroupReview, ServerFnError> {
    let state = expect_context::<crate::host::state::AppState>();
    let result = async {
        if draft.catalog_token.is_empty() {
            return Err(ersatzrs_core::repositories::RepositoryError::Conflict(
                "element-group-stale".into(),
            ));
        }
        state
            .application
            .ports()
            .element_groups()?
            .review(&draft)
            .await
    }
    .await;
    response(&state, result).await
}

#[server(prefix = "/admin-api", input = leptos::server_fn::codec::Json)]
pub async fn save_element_group(
    draft: GroupDraft,
    review_token: String,
) -> Result<i64, ServerFnError> {
    let state = expect_context::<crate::host::state::AppState>();
    let result = async {
        if draft.catalog_token.is_empty() {
            return Err(ersatzrs_core::repositories::RepositoryError::Conflict(
                "element-group-stale".into(),
            ));
        }
        state
            .application
            .ports()
            .element_groups()?
            .save(&draft, &review_token)
            .await
    }
    .await;
    response(&state, result).await
}

#[server(prefix = "/admin-api")]
pub async fn prepare_element_group_export(
    id: i64,
    snapshot: String,
) -> Result<String, ServerFnError> {
    let state = expect_context::<crate::host::state::AppState>();
    let result = async {
        state
            .application
            .ports()
            .element_groups()?
            .prepare_export(id, &snapshot)
            .await
    }
    .await;
    response(&state, result).await
}

#[server(prefix = "/admin-api", input = leptos::server_fn::codec::Json)]
pub async fn delete_unlinked_element_group(id: i64, revision: i64) -> Result<(), ServerFnError> {
    let state = expect_context::<crate::host::state::AppState>();
    let result = async {
        state
            .application
            .ports()
            .element_groups()?
            .delete_unlinked(id, revision)
            .await
    }
    .await;
    response(&state, result).await
}
