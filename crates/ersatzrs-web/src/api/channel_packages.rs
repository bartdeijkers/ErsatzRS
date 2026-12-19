//! Same-origin form actions shared by the hydrated and plain Channels views.

use axum::{
    extract::{multipart::MultipartRejection, rejection::FormRejection, Form, Multipart, State},
    response::Redirect,
};
use ersatzrs_app::channel_packages::{Action, Confirmation, ReviewError};
use ersatzrs_infra::channel_package::MAX_PACKAGE_BYTES;
use serde::Deserialize;
use uuid::Uuid;

use crate::host::state::AppState;

// Permit multipart framing, but never let the archive itself exceed the wire limit.
pub(crate) const BODY_LIMIT: usize = MAX_PACKAGE_BYTES + 64 * 1024;
static UPLOAD: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

fn result(code: &str) -> Redirect {
    Redirect::to(&format!("/channels?package={code}#channel-package"))
}

fn error(reason: ReviewError) -> Redirect {
    result(match reason {
        ReviewError::Disabled => "disabled",
        ReviewError::Invalid => "invalid",
        ReviewError::Stale => "stale",
        ReviewError::Conflict => "conflict",
        ReviewError::Unavailable => "failed",
    })
}

pub(crate) async fn preview(
    State(state): State<AppState>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Redirect {
    match state.application.unverified_addon_sources_enabled().await {
        Ok(true) => {}
        Ok(false) => return result("disabled"),
        Err(_) => return result("failed"),
    }
    let Ok(multipart) = multipart else {
        return result("invalid");
    };
    let Ok(_slot) = UPLOAD.try_acquire() else {
        return result("failed");
    };
    let upload =
        super::addons::file_review::read_single_upload(multipart, "package", MAX_PACKAGE_BYTES);
    let bytes = match tokio::time::timeout(std::time::Duration::from_secs(90), upload).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err("too-large")) => return result("too-large"),
        Ok(Err(_)) => return result("invalid"),
        Err(_) => return result("failed"),
    };
    match state.application.prepare_channel_package(bytes).await {
        Ok(link) => result(&link.to_string()),
        Err(reason) => error(reason),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Confirm {
    token: Uuid,
    sha256: String,
}

pub(crate) async fn confirm(
    State(state): State<AppState>,
    form: Result<Form<Confirm>, FormRejection>,
) -> Redirect {
    let Ok(Form(form)) = form else {
        return result("stale");
    };
    match state
        .application
        .confirm_channel_package(form.token, &form.sha256)
        .await
    {
        Ok(Confirmation::Created(id)) => result(&format!("created-{id}")),
        Ok(Confirmation::Replacing(id)) => result(&format!("replaced-{id}")),
        Err(reason) => error(reason),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manage {
    channel_id: i64,
    revision: i64,
    action: String,
    position: Option<i64>,
}

pub(crate) async fn manage(
    State(state): State<AppState>,
    form: Result<Form<Manage>, FormRejection>,
) -> Redirect {
    let Ok(Form(form)) = form else {
        return result("manage-error");
    };
    let (action, notice) = match (form.action.as_str(), form.position) {
        ("retry", Some(position)) if position >= 0 => (Action::Retry(position), "retried"),
        ("refresh", None) => (Action::Refresh, "refreshed"),
        ("daily-on", None) => (Action::SetDaily(true), "scheduled"),
        ("daily-off", None) => (Action::SetDaily(false), "unscheduled"),
        ("detach", None) => (Action::Detach, "detached"),
        _ => return result("manage-error"),
    };
    match state
        .application
        .manage_channel_package(form.channel_id, form.revision, action)
        .await
    {
        Ok(()) if matches!(action, Action::Retry(_)) => {
            result(&format!("retried-{}", form.channel_id))
        }
        Ok(()) => result(notice),
        Err(_) => result("manage-error"),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Cancel {
    token: Uuid,
}

pub(crate) async fn cancel(
    State(state): State<AppState>,
    form: Result<Form<Cancel>, FormRejection>,
) -> Redirect {
    let Ok(Form(form)) = form else {
        return result("stale");
    };
    match state.application.cancel_channel_package(form.token) {
        Ok(()) => result("cancelled"),
        Err(reason) => error(reason),
    }
}
