//! Exercise the real management forms while the jukebox is the only bound source.
use super::Fixture;
use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
};
use std::collections::BTreeMap;
use tower::ServiceExt as _;

pub(super) async fn assert_standalone(fixture: &Fixture, code: &str) -> i64 {
    crate::authoring::setting(
        fixture,
        "teletext.authoring.policy",
        &super::super::admin_preparation::policy().to_string(),
    )
    .await;
    let app = ersatzrs_web::host::router::build_app(fixture.state.clone());
    let screen = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/channels/1/teletext?tab=sources")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(screen.status(), StatusCode::OK);
    let html = String::from_utf8(
        to_bytes(screen.into_body(), 8 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    let form = html
        .split_once("action=\"/admin-api/teletext/atlas/save\"")
        .expect("normal Atlas publication form")
        .1
        .split_once("</form>")
        .unwrap()
        .0;
    let mut fields = BTreeMap::new();
    for input in form
        .split("<input")
        .skip(1)
        .filter_map(|s| s.split_once('>').map(|v| v.0))
    {
        if input.contains("type=\"hidden\"") {
            let attr = |name: &str| {
                let key = format!(r#"{name}=""#);
                input
                    .split_once(&key)
                    .and_then(|(_, v)| v.split_once('"'))
                    .map(|(v, _)| {
                        v.replace("&quot;", r#"""#)
                            .replace("&lt;", "<")
                            .replace("&gt;", ">")
                            .replace("&amp;", "&")
                    })
            };
            fields.insert(attr("name").unwrap(), attr("value").unwrap());
        }
    }
    assert_eq!(fields.get("channel_id").map(String::as_str), Some("1"));
    assert_eq!(fields.get("layout").map(String::as_str), Some("[]"));
    fields.insert("page".into(), "300".into());
    fields.insert("subcode".into(), "0".into());
    let post = |path: &str| {
        Request::post(path)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(serde_urlencoded::to_string(&fields).unwrap()))
            .unwrap()
    };
    let picture = app
        .clone()
        .oneshot(post("/admin-api/teletext/atlas/picture"))
        .await
        .unwrap();
    let status = picture.status();
    let bytes = to_bytes(picture.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let image: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(image["owner"]["page"], 300);
    assert!(image["image"].as_str().unwrap().starts_with("data:image/"));
    let saved = app
        .oneshot(post("/admin-api/teletext/atlas/save"))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    let location = saved.headers()[header::LOCATION].to_str().unwrap();
    assert!(
        !location.contains("error") && !location.contains("guide=off"),
        "{location}"
    );
    assert_accepted_edition(fixture, code).await
}

async fn assert_accepted_edition(fixture: &Fixture, code: &str) -> i64 {
    let application = &fixture.state.application;
    let accepted = application
        .accepted_teletext_generation(1)
        .await
        .unwrap()
        .expect("published jukebox edition");
    let stored = application
        .teletext_design_revision(
            accepted.request.design_id,
            accepted.request.revision,
            16 * 1024 * 1024,
        )
        .await
        .unwrap()
        .unwrap();
    let restored = ersatzrs_app::teletext_design_documents::decode_teletext_design_documents(
        &stored.document,
        crate::designs::budget(),
    )
    .unwrap()
    .into_parts();
    let fence = restored.guide_source.expect("source-bound original");
    let source = fence.jukebox.expect("jukebox source");
    let edition = ersatzrs_infra::jukebox_viewer::published_catalog(&fixture.state.pool, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(source.channel_id, 1);
    assert_eq!(source.generation, Some(edition.generation.parse().unwrap()));
    assert!(fence.channel_ids.is_empty());
    let clip = format!("{code} Request clip");
    assert!(restored.documents.iter().any(|document| {
        document.pages_draft().pages.iter().any(|page| {
            page.address.page.get() == 300
                && page.rows.iter().flat_map(|row| &row.runs).any(|run| {
                    matches!(&run.content, ersatzrs_domain::TeletextRunContent::Text { text } if text.contains(&clip))
                })
        })
    }));
    accepted.id
}
