//! Image folder duration overrides for the still image browser.
use leptos::prelude::*;

use crate::admin::i18n::{tr, TextKey};
use crate::admin::ui::primitives::resource_state::{
    admin_loading_resource_view, admin_result_view,
};
use leptos::server_fn::ServerFn as _;

stylance::import_crate_style!(style, "src/admin/pages/media/image_folders.module.css");

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ImageFolder {
    id: i64,
    path: String,
    seconds: Option<f64>,
}

#[server(prefix = "/admin-api")]
async fn image_folders() -> Result<Vec<ImageFolder>, ServerFnError> {
    let state = expect_context::<crate::host::state::AppState>();
    Ok(state
        .application
        .list_image_folders()
        .await?
        .into_iter()
        .map(|row| ImageFolder {
            id: row.id,
            path: row.path,
            seconds: row.duration_seconds,
        })
        .collect())
}

#[server(prefix = "/admin-api")]
async fn save_image_folder_duration(folder: i64, seconds: String) -> Result<(), ServerFnError> {
    let state = expect_context::<crate::host::state::AppState>();
    let value = seconds.trim();
    let duration = (!value.is_empty())
        .then(|| value.parse::<f64>())
        .transpose();
    let saved = match duration {
        Ok(value) => state
            .application
            .set_image_folder_duration(folder, value)
            .await
            .is_ok(),
        Err(_) => false,
    };
    let result = if saved { "saved" } else { "failed" };
    leptos_axum::redirect(&format!(
        "/media/browser/images?duration={result}#image-folder-{folder}"
    ));
    Ok(())
}

#[component]
pub(super) fn ImageFolderSettings() -> impl IntoView {
    let result = leptos_router::hooks::use_query_map().with_untracked(|p| p.get("duration"));
    let message = match result.as_deref() {
        Some("saved") => Some(TextKey::ImageDurationSaved),
        Some("failed") => Some(TextKey::SettingsSaveFailed),
        _ => None,
    };
    let folders = Resource::new_blocking(|| (), |()| image_folders());
    view! {
        <Suspense fallback=admin_loading_resource_view>
            {move || folders.get().map(|result| admin_result_view(result, |rows| {
                if rows.is_empty() && message.is_none() {
                    return ().into_any();
                }
                view! {
                    <details class=style::folders open=message.is_some()>
                        <summary>{tr(TextKey::ImageFolderDurations)}</summary>
                        <p>{tr(TextKey::ImageDurationHelp)}</p>
                        {message.map(|key| view! { <p role="status">{tr(key)}</p> })}
                        {rows.into_iter().map(|row| {
                            let input_id = format!("image-seconds-{}", row.id);
                            view! {
                                <form method="post" action=SaveImageFolderDuration::PATH
                                    id=format!("image-folder-{}", row.id) class=style::folder>
                                    <input type="hidden" name="folder" value=row.id/>
                                    <label for=input_id.clone()>{row.path}</label>
                                    <label for=input_id.clone()>{tr(TextKey::DurationSeconds)}</label>
                                    <input id=input_id name="seconds" type="number" min="0.01" step="0.01"
                                        value=row.seconds.map_or_default(|s| s.to_string())/>
                                    <button type="submit">{tr(TextKey::Save)}</button>
                                </form>
                            }
                        }).collect_view()}
                    </details>
                }.into_any()
            }))}
        </Suspense>
    }
}
