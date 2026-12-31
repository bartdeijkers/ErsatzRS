use std::collections::BTreeMap;

use ersatzrs_addon_contract::AddonManifest;
use ersatzrs_domain::addon_file_review::{AddonFileKind, AddonFileReview};
use leptos::prelude::*;

use super::{
    dependencies_view, localized, official_source, permissions_view, refresh_timestamp,
    status_badge, style, AddonOverview, AddonRepositoryRow,
};
use crate::admin::i18n::{tr, TextKey};
use crate::admin::ui::primitives::button::{btn_class, ButtonVariant};
use crate::admin::ui::primitives::resource_state::AdminErrorState;

const PAGE: &str = "/settings/addons?view=sources";
const FILES: &str = "/settings/addons?view=sources#install-from-file";

#[derive(Default)]
pub(super) struct SourceRoute {
    pub official: String,
    pub result: String,
    pub review: Option<String>,
    pub repository: Option<String>,
    pub remove: Option<String>,
    pub confirm_trust: bool,
    pub advanced: bool,
}

pub(super) fn page(data: AddonOverview, route: &SourceRoute) -> AnyView {
    view! {
        <section class=style::page data-stitch-surface data-testid="addons-settings-page">
            <header class=style::page_header><h1>{tr(TextKey::Addons)}</h1>
                <a class=style::back href="/settings/addons">{"← "}{tr(TextKey::BackToAddons)}</a>
            </header>
            {source_panels(data, route)}
        </section>
    }
    .into_any()
}

pub(super) fn panels(data: AddonOverview) -> AnyView {
    source_panels(data, &SourceRoute::default())
}

fn source_panels(data: AddonOverview, route: &SourceRoute) -> AnyView {
    let mut counts = BTreeMap::<&str, usize>::new();
    for offer in &data.available {
        *counts.entry(&offer.repository_id).or_default() += 1;
    }
    let official = data.repositories.iter().find(|r| r.kind == "official");
    let official_offers = official.map(|r| {
        (
            r.id.clone(),
            counts.get(r.id.as_str()).copied().unwrap_or_default(),
        )
    });
    let review = match load_review(route.review.as_deref()) {
        Ok(review) => review,
        Err(error) => return view! { <AdminErrorState error/> }.into_any(),
    };
    let expired = route.review.is_some() && review.is_none();
    let result = if expired { "expired" } else { &route.result };
    let feedback = feedback(result);
    let imported = data.repositories.iter().find(|repo| {
        result == "repository-imported"
            && repo.kind == "bundle"
            && Some(&repo.id) == route.repository.as_ref()
    });
    let receipt_link = imported.map(|repo| {
        view! {
            <a href=browse_url(&repo.id)>{tr(TextKey::BrowseAddons)}" · "{repo.name.clone()}</a>
        }
    });
    let unknown = data.unverified_sources_enabled;
    let local_repos = data
        .repositories
        .iter()
        .filter(|r| r.kind != "official")
        .collect::<Vec<_>>();
    let confirm_remove = local_repos
        .iter()
        .copied()
        .find(|r| r.kind == "bundle" && Some(&r.id) == route.remove.as_ref());
    let review_token = review.as_ref().map(|value| value.token.clone());
    let review_query = review_token
        .as_ref()
        .map_or_default(|token| format!("&review={}", urlencoding::encode(token)));
    let trust_href = format!("{PAGE}&trust=enable{review_query}#addon-trust-decision");
    let show_trust = route.confirm_trust && !unknown;
    let picker_disabled = !unknown;
    let open_advanced = route.advanced;
    view! {
            <div class=style::sources>
                {official_source::controls(data.official_source, &route.official, official_offers)}
                <section id="install-from-file" tabindex="-1" class=style::source_panel aria-labelledby="addon-file-heading">
                    <h2 class=style::section_heading id="addon-file-heading">{tr(TextKey::InstallFromFile)}</h2>
                    <p id="addon-file-intro" class=style::section_help>{tr(TextKey::FileInstallHelp)}</p>
                    {feedback.map(|(key, error)| view! { <p class=style::action_feedback role=if error { "alert" } else { "status" }>{tr(key)}" "{receipt_link}</p> })}
                    <div class=style::policy_bar>
                        <div>
                            <strong>{tr(TextKey::UnknownSources)}" · "{tr(if unknown { TextKey::Enabled } else { TextKey::Disabled })}</strong>
                            <p id="addon-unknown-help" class=style::section_help>{tr(TextKey::UnknownSourcesHelp)}</p>
                        </div>
                        {if unknown { view! {
                            <form method="post" action="/admin-api/addons/unknown-sources">
                                <input type="hidden" name="enabled" value="false"/>
                                <button type="submit" class=btn_class(ButtonVariant::Secondary)>{tr(TextKey::Disable)}</button>
                            </form>
                        }.into_any() } else { view! {
                            <a class=btn_class(ButtonVariant::Secondary) data-testid="allow-unknown-sources"
                                href=trust_href>{tr(TextKey::Enable)}</a>
                        }.into_any() }}
                    </div>
                    {show_trust.then(|| trust_decision(review_token))}
                    {review.map_or_else(|| view! {
                        <form class=style::source_form method="post" enctype="multipart/form-data" action="/admin-api/addons/file-review">
                            <label for="addon-zip">{tr(TextKey::FileZipLabel)}</label>
                            <input id="addon-zip" name="file" type="file" required disabled=picker_disabled
                                accept=".zip,application/zip" aria-describedby=if picker_disabled { "addon-zip-help" } else { "addon-file-intro" }/>
                            <p id="addon-zip-help" class=style::section_help hidden=!picker_disabled>{tr(TextKey::UnknownSourcesRequired)}</p>
                            <button type="submit" class=btn_class(ButtonVariant::Primary) disabled=picker_disabled>{tr(TextKey::FileReview)}</button>
                        </form>
                    }.into_any(), |value| file_review(value, unknown))}
                </section>
                {(!local_repos.is_empty()).then(|| view! {
                    <section class=style::source_panel aria-labelledby="source-list-heading" id="local-repositories">
                        <h2 id="source-list-heading" class=style::section_heading>{tr(TextKey::AddonRepositories)}</h2>
                        {local_repos.iter().map(|repo| local_repository(repo, counts.get(repo.id.as_str()).copied().unwrap_or_default())).collect_view()}
                        {confirm_remove.map(remove_decision)}
                    </section>
                })}
                <details id="addon-source-advanced" class=style::source_panel open=open_advanced>
                    <summary>{tr(TextKey::FileAdvancedGit)}</summary>
                    <div class=style::source_form>
                        <p>{tr(TextKey::FileGitHelp)}</p>
                        <label for="addon-checkout-path">{tr(TextKey::FileCheckoutFolder)}</label>
                        <input id="addon-checkout-path" class=style::checkout_path value=data.checkout_path readonly/>
                        <form method="post" action="/admin-api/addons/rescan">
                            <button type="submit" disabled=!unknown class=btn_class(ButtonVariant::Secondary)>{tr(TextKey::FileRescan)}</button>
                        </form>
                        <p class=style::section_help hidden=unknown>{tr(TextKey::UnknownSourcesRequired)}</p>
                    </div>
                </details>
            </div>
    }.into_any()
}

fn load_review(token: Option<&str>) -> Result<Option<AddonFileReview<AddonManifest>>, String> {
    #[cfg(feature = "ssr")]
    if let Some(token) = token {
        return tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current()
                .block_on(crate::admin::server_fns::addons::load_addon_file_review(
                    token.to_owned(),
                ))
                .map_err(|error| error.to_string())
        });
    }
    #[cfg(not(feature = "ssr"))]
    let _ = token;
    Ok(None)
}

pub(super) fn browse_url(repository: &str) -> String {
    format!("/settings/addons?view=browse&state=repository%3A{repository}")
}

fn feedback(result: &str) -> Option<(TextKey, bool)> {
    let value = match result {
        "repository-imported" => (TextKey::FileRepoImported, false),
        "removed" => (TextKey::FileSourceRemoved, false),
        "cancelled" => (TextKey::ModalCancelled, false),
        "unknown-saved" => (TextKey::Saved, false),
        "rescanned" => (TextKey::FileScanned, false),
        "expired" => (TextKey::FileReviewExpired, true),
        "invalid-file" => (TextKey::FileInvalid, true),
        "too-large" => (TextKey::FileTooLarge, true),
        "missing-file" => (TextKey::FileMissing, true),
        "unknown-required" => (TextKey::UnknownSourcesRequired, true),
        "conflict" | "changed" => (TextKey::FileReviewConflict, true),
        "busy" => (TextKey::FileReviewBusy, true),
        "unavailable" | "invalid-path" => (TextKey::FileUnavailable, true),
        _ => return None,
    };
    Some(value)
}

fn trust_decision(review_token: Option<String>) -> impl IntoView {
    let cancel = review_token.as_ref().map_or_else(
        || FILES.to_owned(),
        |token| {
            format!(
                "{PAGE}&review={}#addon-file-review",
                urlencoding::encode(token)
            )
        },
    );
    view! {
        <section id="addon-trust-decision" tabindex="-1" class=style::source_decision aria-labelledby="trust-heading">
            <h3 id="trust-heading">{tr(TextKey::UnknownSources)}</h3>
            <p>{tr(TextKey::FileTrustDecision)}</p>
            <form method="post" action="/admin-api/addons/unknown-sources" class=style::section_actions>
                <input type="hidden" name="enabled" value="true"/>
                {review_token.map(|token| view! { <input type="hidden" name="token" value=token/> })}
                <a href=cancel>{tr(TextKey::Cancel)}</a>
                <button type="submit" data-testid="confirm-unknown-sources" class=btn_class(ButtonVariant::Primary)>{tr(TextKey::Confirm)}</button>
            </form>
        </section>
    }
}

fn file_review(review: AddonFileReview<AddonManifest>, unknown: bool) -> AnyView {
    let (heading, details, confirm) = match review.package {
        AddonFileKind::Addon { manifest } => {
            let capabilities = manifest.capabilities.iter().map(|cap| cap.id.clone()).collect::<Vec<_>>();
            (TextKey::AddonPackage, view! {
                <p><strong>{localized(&manifest.name)}</strong>" · "{manifest.version.to_string()}</p>
                <p><code>{manifest.id}</code></p>
                <p>{localized(&manifest.summary)}</p>
                {permissions_view(&capabilities, &manifest.permissions)}
                {dependencies_view(&manifest.dependencies)}
            }.into_any(), TextKey::Install)
        },
        AddonFileKind::Repository { id, name, offers } => (TextKey::RepositoryPackage, view! {
            <p><strong>{name}</strong>" · "<code>{id}</code></p>
            <dl class=style::source_facts><dt>{tr(TextKey::AvailableAddons)}</dt><dd>{offers}</dd></dl>
            <p>{tr(TextKey::FileRepoReviewHelp)}</p>
        }.into_any(), TextKey::AddRepository),
    };
    view! {
        <section id="addon-file-review" tabindex="-1" class=style::source_decision aria-labelledby="file-review-heading">
            <h3 id="file-review-heading">{tr(heading)}</h3>{details}
            <div class=style::section_actions>
                <form method="post" action="/admin-api/addons/file-review/cancel">
                    <input type="hidden" name="token" value=review.token.clone()/>
                    <button class=btn_class(ButtonVariant::Secondary)>{tr(TextKey::Cancel)}</button>
                </form>
                <form method="post" action="/admin-api/addons/file-review/confirm">
                    <input type="hidden" name="token" value=review.token/>
                    <button class=btn_class(ButtonVariant::Primary) disabled=!unknown>{tr(confirm)}</button>
                </form>
            </div>
        </section>
    }.into_any()
}

fn local_repository(repo: &AddonRepositoryRow, count: usize) -> AnyView {
    let link = format!("{PAGE}&remove={}#addon-remove-decision", repo.id);
    let status = if repo.last_error.is_some() {
        "warning"
    } else {
        "ready"
    };
    view! {
        <article class=style::source_record data-testid="addon-repository-row">
            <div><strong>{repo.name.clone()}</strong>" "{status_badge(&repo.kind)}</div>
            <p><code>{repo.id.clone()}</code></p>
            <dl class=style::source_facts>
                <dt>{tr(TextKey::AvailableAddons)}</dt><dd>{count}</dd>
                <dt>{tr(TextKey::LastRefresh)}</dt><dd>{refresh_timestamp(Some(&repo.last_scan))}</dd>
                <dt>{tr(TextKey::Status)}</dt><dd>{status_badge(status)}</dd>
            </dl>
            {repo.last_error.clone().map(|error| view! { <p class=style::error>{error}</p> })}
            <div class=style::section_actions>
                {(count > 0).then(|| view! { <a href=browse_url(&repo.id)>{tr(TextKey::BrowseAddons)}</a> })}
                {(repo.kind == "bundle").then(|| view! { <a data-testid="remove-addon-repository" href=link>{tr(TextKey::FileRemoveSource)}</a> })}
            </div>
        </article>
    }.into_any()
}

fn remove_decision(repo: &AddonRepositoryRow) -> AnyView {
    view! {
        <section id="addon-remove-decision" tabindex="-1" class=style::source_decision aria-labelledby="repo-remove-heading">
            <h3 id="repo-remove-heading">{tr(TextKey::FileRemoveSource)}" · "{repo.name.clone()}</h3>
            <p>{tr(TextKey::FileRemoveHelp)}</p>
            <form class=style::section_actions method="post" action="/admin-api/addons/repository-bundle/remove">
                <input type="hidden" name="repository_id" value=repo.id.clone()/>
                <a href="/settings/addons?view=sources#local-repositories">{tr(TextKey::Cancel)}</a>
                <button type="submit" data-testid="confirm-remove-addon-repository" class=btn_class(ButtonVariant::Danger)>{tr(TextKey::FileRemoveSource)}</button>
            </form>
        </section>
    }.into_any()
}
