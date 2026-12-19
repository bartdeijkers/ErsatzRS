//! Native form actions for the Sources page, including its no-JavaScript workflow.

use crate::host::state::AppState;
use axum::{
    extract::{
        multipart::{MultipartError, MultipartRejection},
        rejection::FormRejection,
        Form, Multipart, State,
    },
    http::StatusCode,
    response::Redirect,
};
use ersatzrs_app::ports::AddonFileReviewError;
use ersatzrs_domain::addon_file_review::AddonFileKind;
use serde::Deserialize;

pub const MAX_REPOSITORY_UPLOAD_BYTES: usize = 512 * 1024 * 1024;
// Bound the process-wide upload buffer before reading a potentially large repository ZIP.
static UPLOAD_SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
const UPLOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_mins(10);
const SOURCES: &str = "/settings/addons?view=sources";

#[derive(Deserialize)]
pub struct ReviewForm {
    token: String,
}

#[derive(Deserialize)]
pub struct TrustForm {
    enabled: bool,
    token: Option<String>,
}

fn result(code: &str) -> Redirect {
    Redirect::to(&format!(
        "{SOURCES}&sources_result={code}#install-from-file"
    ))
}

fn review_result(code: &str, token: &str) -> Redirect {
    // Limit reflected input even when a client submits a forged form directly.
    if token.len() != 36 || uuid::Uuid::try_parse(token).is_err() {
        return result("expired");
    }
    Redirect::to(&format!(
        "{SOURCES}&sources_result={code}&review={}#addon-file-review",
        urlencoding::encode(token)
    ))
}

fn review_error(error: &AddonFileReviewError, token: Option<&str>) -> Redirect {
    let code = match error {
        AddonFileReviewError::Expired => return result("expired"),
        AddonFileReviewError::UnknownSourcesDisabled => "unknown-required",
        AddonFileReviewError::Invalid => "invalid-file",
        AddonFileReviewError::Busy => "busy",
        AddonFileReviewError::Conflict => "conflict",
        AddonFileReviewError::Unavailable => "unavailable",
    };
    token.map_or_else(|| result(code), |value| review_result(code, value))
}

fn invalid_multipart(error: &MultipartError) -> &'static str {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        "too-large"
    } else {
        "invalid-file"
    }
}

async fn read_upload(multipart: Multipart, limit: usize) -> Result<Vec<u8>, &'static str> {
    read_single_upload(multipart, "file", limit).await
}

pub(in crate::api) async fn read_single_upload(
    mut multipart: Multipart,
    field_name: &str,
    limit: usize,
) -> Result<Vec<u8>, &'static str> {
    let mut field = multipart
        .next_field()
        .await
        .map_err(|e| invalid_multipart(&e))?
        .ok_or("missing-file")?;
    if field.name() != Some(field_name) || field.file_name().is_none_or(str::is_empty) {
        return Err("missing-file");
    }
    let mut archive = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(|e| invalid_multipart(&e))? {
        if chunk.len() > limit - archive.len() {
            return Err("too-large");
        }
        archive.extend_from_slice(&chunk);
    }
    drop(field); // multer permits only one live field while advancing the stream.
    if archive.is_empty() {
        return Err("missing-file");
    }
    if multipart
        .next_field()
        .await
        .map_err(|e| invalid_multipart(&e))?
        .is_some()
    {
        return Err("invalid-file");
    }
    Ok(archive)
}

pub async fn prepare(
    State(state): State<AppState>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Redirect {
    let Ok(multipart) = multipart else {
        return result("invalid-file");
    };
    // Admission precedes reading any body chunks. Staging and publication
    // independently recheck the policy in case it changes during this upload.
    match state.application.unverified_addon_sources_enabled().await {
        Ok(true) => {}
        Ok(false) => return result("unknown-required"),
        Err(_) => return result("unavailable"),
    }
    let Ok(_slot) = UPLOAD_SLOT.try_acquire() else {
        return result("busy");
    };
    let upload = read_upload(multipart, MAX_REPOSITORY_UPLOAD_BYTES);
    let archive = match tokio::time::timeout(UPLOAD_TIMEOUT, upload).await {
        Ok(Ok(archive)) => archive,
        Ok(Err(code)) => return result(code),
        Err(_) => return result("unavailable"),
    };
    match state.application.prepare_addon_file_review(archive).await {
        Ok(review) => Redirect::to(&format!(
            "{SOURCES}&review={}#addon-file-review",
            urlencoding::encode(&review.token)
        )),
        Err(error) => review_error(&error, None),
    }
}

pub async fn confirm(
    State(state): State<AppState>,
    form: Result<Form<ReviewForm>, FormRejection>,
) -> Redirect {
    let Ok(Form(form)) = form else {
        return result("expired");
    };
    match state
        .application
        .confirm_addon_file_review(&form.token)
        .await
    {
        Ok(review) => match review.package {
            AddonFileKind::Addon { manifest } => Redirect::to(&format!(
                "/settings/addons/{}?sources_result=package-installed",
                urlencoding::encode(&manifest.id)
            )),
            AddonFileKind::Repository { id, .. } => Redirect::to(&format!(
                "{SOURCES}&sources_result=repository-imported&repository={}#install-from-file",
                urlencoding::encode(&id)
            )),
        },
        Err(error) => review_error(&error, Some(&form.token)),
    }
}

pub async fn cancel(
    State(state): State<AppState>,
    form: Result<Form<ReviewForm>, FormRejection>,
) -> Redirect {
    let Ok(Form(form)) = form else {
        return result("expired");
    };
    match state
        .application
        .cancel_addon_file_review(&form.token)
        .await
    {
        Ok(()) => result("cancelled"),
        Err(error) => review_error(&error, Some(&form.token)),
    }
}

pub async fn set_unknown_sources(
    State(state): State<AppState>,
    form: Result<Form<TrustForm>, FormRejection>,
) -> Redirect {
    let Ok(Form(form)) = form else {
        return result("unavailable");
    };
    let code = if state
        .application
        .set_unverified_addon_sources(form.enabled)
        .await
        .is_ok()
    {
        "unknown-saved"
    } else {
        "unavailable"
    };
    form.token
        .as_deref()
        .map_or_else(|| result(code), |token| review_result(code, token))
}

pub async fn rescan(State(state): State<AppState>) -> Redirect {
    let code = if state.application.scan_addon_repositories().await.is_ok() {
        "rescanned"
    } else {
        "unavailable"
    };
    Redirect::to(&format!(
        "{SOURCES}&sources_result={code}&advanced=1#addon-source-advanced"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        extract::FromRequest,
        http::{header, Request},
    };

    async fn multipart(parts: &[(&str, &str, &str)]) -> Multipart {
        use std::fmt::Write as _;
        let mut body = String::new();
        for (name, filename, data) in parts {
            write!(body, "--zip\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\n\r\n{data}\r\n").unwrap();
        }
        body.push_str("--zip--\r\n");
        let request = Request::builder()
            .header(header::CONTENT_TYPE, "multipart/form-data; boundary=zip")
            .body(Body::from(body))
            .unwrap();
        Multipart::from_request(request, &()).await.unwrap()
    }

    #[tokio::test]
    async fn multipart_accepts_one_named_file_within_its_streaming_limit() {
        let file = ("file", "package.zip", "1234");
        assert_eq!(
            read_upload(multipart(&[file]).await, 4).await.unwrap(),
            b"1234"
        );
        for (parts, limit, error) in [
            (vec![file, file], 4, "invalid-file"),
            (vec![file], 3, "too-large"),
            (vec![("file", "", "")], 4, "missing-file"),
            (vec![("file", "empty.zip", "")], 4, "missing-file"),
            (vec![("other", "package.zip", "123")], 4, "missing-file"),
        ] {
            assert_eq!(
                read_upload(multipart(&parts).await, limit).await,
                Err(error)
            );
        }
    }
}
