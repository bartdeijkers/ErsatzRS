//! Read-only links address a bounded diagnostic page. Only the form action
//! can retry an item and it carries no source URL or provider data.
use super::{
    btn_class,
    manage::{ENDPOINT, MANAGE},
    style, tr, ButtonVariant, TextKey,
};
use crate::admin::i18n::page_of;
use ersatzrs_app::channel_packages::{Availability, Problem, Programme, Report, State};
use leptos::prelude::*;

#[cfg(test)]
mod tests;

pub(super) fn link(id: i64) -> impl IntoView {
    view! {
        <a class=btn_class(ButtonVariant::Secondary) data-testid="channel-package-items"
            href=format!("/channels?package=items-{id}#channel-package")>
            {tr(TextKey::ChannelProgramming)}
        </a>
    }
}

fn category(filter: Option<Availability>) -> (&'static str, TextKey) {
    match filter {
        None => ("all", TextKey::All),
        Some(Availability::Available) => ("available", TextKey::Available),
        Some(Availability::Unavailable) => ("unavailable", TextKey::Unavailable),
        Some(Availability::Unknown) => ("unknown", TextKey::UnknownAvailability),
    }
}

fn url(id: i64, filter: Option<Availability>, page: i64, retained: bool) -> String {
    let (group, _) = category(filter);
    let source = if retained { "retained" } else { "items" };
    format!("/channels?package={source}-{id}-{group}-{page}#channel-package")
}

fn problem_label(problem: Problem) -> TextKey {
    match problem {
        Problem::NoProvider => TextKey::ChannelPackageNoProvider,
        Problem::Ambiguous => TextKey::ChannelPackageAmbiguous,
        Problem::Unsupported => TextKey::ChannelPackageUnsupported,
        Problem::ProviderFailed => TextKey::ChannelPackageProviderFailed,
        Problem::NotSingle => TextKey::ChannelPackageNotSingle,
        Problem::Unavailable => TextKey::ChannelPackageUnavailable,
        Problem::Unknown => TextKey::ChannelPackageUnknown,
        Problem::Interrupted => TextKey::ChannelPackageInterrupted,
        Problem::Publication => TextKey::ChannelProgrammingPublication,
        Problem::Feed => TextKey::ChannelProgrammingFeed,
    }
}

fn filters(report: &Report) -> impl IntoView {
    let groups = [
        (None, report.available + report.unavailable + report.unknown),
        (Some(Availability::Available), report.available),
        (Some(Availability::Unavailable), report.unavailable),
        (Some(Availability::Unknown), report.unknown),
    ];
    let links = groups
        .into_iter()
        .map(|(filter, count)| {
            let (slug, label) = category(filter);
            let selected = report.filter == filter;
            let variant = if selected {
                ButtonVariant::Primary
            } else {
                ButtonVariant::Text
            };
            view! {
                <a class=btn_class(variant) href=url(report.channel_id, filter, 1, report.retained)
                    data-testid=format!("package-{slug}") aria-current=selected.then_some("page")>
                    {tr(label)} " " <strong>{count}</strong>
                </a>
            }
        })
        .collect_view();
    view! { <nav aria-label=tr(TextKey::Filters) class=style::actions>{links}</nav> }
}

fn pages(report: &Report) -> impl IntoView {
    let id = report.channel_id;
    let filter = report.filter;
    let page = report.page;
    let pages = report.pages;
    let retained = report.retained;
    (pages > 1).then(|| view! {
        <nav class=style::actions aria-label=tr(TextKey::Items)>
            {(page > 1).then(|| view! {
                <a class=btn_class(ButtonVariant::Secondary) rel="prev"
                    href=url(id, filter, page - 1, retained)>{tr(TextKey::PreviousPage)}</a>
            })}
            <span>{page_of(u32::try_from(page).unwrap_or(1), u32::try_from(pages).unwrap_or(1))}</span>
            {(page < pages).then(|| view! {
                <a class=btn_class(ButtonVariant::Secondary) rel="next"
                    href=url(id, filter, page + 1, retained)>{tr(TextKey::NextPage)}</a>
            })}
        </nav>
    })
}

fn programme(id: i64, revision: i64, item: Programme) -> impl IntoView {
    let (slug, label) = category(Some(item.availability));
    let heading = format!("package-item-{}", item.position);
    let number = item.position + 1;
    let described_by = heading.clone();
    view! {
        <li data-testid="package-programme" data-availability=slug value=number>
            <div class=style::programme>
                <div>
                    <div id=heading>
                        {item.title.map(|title| view! { <strong><bdi>{title}</bdi></strong> })}
                        <code><bdi>{item.item_id}</bdi></code>
                    </div>
                    <p>
                        <strong>{tr(label)}</strong>
                        {item.problem.map(|problem| view! { " " {tr(problem_label(problem))} })}
                    </p>
                </div>
                {item.retryable.then(|| view! {
                    <form class=style::actions method="post" action=ENDPOINT>
                        <input type="hidden" name="channel_id" value=id/>
                        <input type="hidden" name="revision" value=revision/>
                        <input type="hidden" name="position" value=item.position/>
                        <button class=btn_class(ButtonVariant::Secondary) type="submit"
                            aria-describedby=described_by name="action" value="retry"
                            data-testid="package-retry">{tr(TextKey::Retry)}</button>
                    </form>
                })}
            </div>
        </li>
    }
}

pub(super) fn panel(report: Report, retried: bool) -> impl IntoView {
    let id = report.channel_id;
    let revision = report.revision;
    let status = match report.state {
        State::Imported => TextKey::ChannelPackageImported,
        State::Pending => TextKey::ChannelProgrammingPending,
        State::Ready => TextKey::ChannelPackageReady,
        State::Failed => TextKey::Failed,
    };
    let failed = report.state == State::Failed;
    let filters = filters(&report);
    let pages = pages(&report);
    let retained = report.retained;
    let refresh = url(id, report.filter, report.page, retained);
    let switch = report.has_retained.then(|| view! {
        <div class=style::actions>
            <strong>{tr(if retained {TextKey::ChannelPackageActiveBundle} else {TextKey::ChannelPackageLastAttempt})}</strong>
            <a class=btn_class(ButtonVariant::Secondary) href=url(id, None, 1, !retained)
                data-testid="package-switch-report">
                {tr(if retained {TextKey::ChannelPackageLastAttempt} else {TextKey::ChannelPackageActiveBundle})}
            </a>
        </div>
    });
    let rows = if report.items.is_empty() {
        view! { <p class=style::hint>{tr(TextKey::NoItemsToDisplay)}</p> }.into_any()
    } else {
        view! {
            <ol class=style::programmes>
                {report.items.into_iter().map(|item| programme(id, revision, item)).collect_view()}
            </ol>
        }
        .into_any()
    };
    view! {
        <article class=style::managed aria-labelledby="package-channel" data-testid="package-report">
            <h3 id="package-channel"><a href=format!("/channels/{id}")><bdi>{report.name}</bdi></a></h3>
            <code>{report.package_id}</code>
            <p role="status" data-testid="package-state">
                {retried.then(|| view! { {tr(TextKey::ChannelPackageRetried)} " " })}
                <strong>{tr(status)}</strong>
                {(failed && report.has_lineup).then(|| view! { " " {tr(TextKey::ChannelPackageRetained)} })}
            </p>
            {report.failure.map(|problem| view! {
                <p class=style::error role="alert">{tr(problem_label(problem))}</p>
            })}
            {failed.then(|| view! { <p>{tr(TextKey::ChannelPackageRecovery)}</p> })}
            <div class=style::actions>
                <a class=btn_class(ButtonVariant::Secondary) href=refresh
                    data-testid="package-reload">{tr(TextKey::Refresh)}</a>
                <a class=btn_class(ButtonVariant::Text) href=MANAGE>{tr(TextKey::ChannelPackageManage)}</a>
                <a class=btn_class(ButtonVariant::Text) href="/settings/addons">{tr(TextKey::Addons)}</a>
                <a class=btn_class(ButtonVariant::Text) href="/system/health">{tr(TextKey::HealthChecks)}</a>
            </div>
            {switch}
            {filters}
            {rows}
            {pages}
        </article>
    }
}
