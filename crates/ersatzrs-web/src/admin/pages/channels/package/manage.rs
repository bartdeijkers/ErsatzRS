//! Revision-checked SSR controls. Only the explicit POST on the detach
//! review page changes an attachment; following a link is always read-only.
use super::{btn_class, style, tr, ButtonVariant, PackageState, TextKey};
use leptos::prelude::*;

pub(super) const MANAGE: &str = "/channels?package=manage#channel-package";
pub(super) const ENDPOINT: &str = "/admin-api/channels/packages/manage";

#[derive(Clone, Copy)]
pub(crate) enum Management {
    List,
    Notice(TextKey),
    Replaced(i64),
    Detach(i64),
    Error,
}

impl Management {
    pub(crate) fn parse(code: &str) -> Option<Self> {
        let id = |prefix| {
            code.strip_prefix(prefix)?
                .parse::<i64>()
                .ok()
                .filter(|id| *id > 0)
        };
        Some(match code {
            "manage" => Self::List,
            "refreshed" => Self::Notice(TextKey::ChannelPackageRefreshQueued),
            "scheduled" => Self::Notice(TextKey::ChannelPackageDailyEnabled),
            "unscheduled" => Self::Notice(TextKey::ChannelPackageDailyDisabled),
            "detached" => Self::Notice(TextKey::ChannelPackageDetached),
            "manage-error" => Self::Error,
            _ if code.starts_with("detach-") => Self::Detach(id("detach-")?),
            _ => Self::Replaced(id("replaced-")?),
        })
    }
}

pub(super) fn unavailable() -> impl IntoView {
    view! {
        <p class=style::error role="alert" data-testid="channel-package-error">
            {tr(TextKey::ChannelPackageManageFailed)}
        </p>
        <div class=style::actions>
            <a class=btn_class(ButtonVariant::Secondary) href=MANAGE>{tr(TextKey::Refresh)}</a>
            <a class=btn_class(ButtonVariant::Text) href="/channels">{tr(TextKey::Close)}</a>
        </div>
    }
}

pub(super) fn panel(view: Management, rows: Vec<PackageState>) -> AnyView {
    let notice = match view {
        Management::Detach(id) => {
            return match rows.into_iter().find(|row| row.channel_id == id) {
                Some(row) => detach(row).into_any(),
                None => unavailable().into_any(),
            };
        }
        Management::Replaced(id) => view! {
            <p role="status" data-testid="channel-package-replaced">
                {tr(TextKey::ChannelPackageReplaced)}
                " " <a href=format!("/channels/{id}")>{tr(TextKey::EditChannel)}</a>
            </p>
        }
        .into_any(),
        Management::Notice(key) => view! {
            <p role="status" data-testid="channel-package-status">{tr(key)}</p>
        }
        .into_any(),
        Management::Error => view! {
            <p class=style::error role="alert" data-testid="channel-package-error">
                {tr(TextKey::ChannelPackageManageFailed)}
            </p>
        }
        .into_any(),
        Management::List => ().into_any(),
    };
    let empty = rows.is_empty();
    view! {
        {notice}
        <p class=style::hint>{tr(if empty {TextKey::ChannelPackageNone} else {TextKey::ChannelPackageManageHelp})}</p>
        {rows.into_iter().map(managed).collect_view()}
        <div class=style::actions>
            <a class=btn_class(ButtonVariant::Secondary) href="/system/health">{tr(TextKey::HealthChecks)}</a>
            <a class=btn_class(ButtonVariant::Text) href="/channels">{tr(TextKey::Close)}</a>
        </div>
    }.into_any()
}

fn managed(row: PackageState) -> impl IntoView {
    let id = row.channel_id;
    let heading = format!("package-channel-{id}");
    let labelled_by = heading.clone();
    let refresh = row.remote.then(|| {
        let (action,label) = if row.scheduled {
            ("daily-off", TextKey::ChannelPackageDailyStop)
        } else {
            ("daily-on", TextKey::ChannelPackageDailyStart)
        };
        view! {
            <input type="hidden" name="channel_id" value=id/>
            <input type="hidden" name="revision" value=row.revision/>
            <button class=btn_class(ButtonVariant::Primary) type="submit"
                name="action" value="refresh" disabled=row.busy data-testid="channel-package-refresh">
                {tr(TextKey::ChannelPackageRefresh)}
            </button>
            <button class=btn_class(ButtonVariant::Secondary) type="submit"
                name="action" value=action data-testid="channel-package-daily">
                {tr(label)}
            </button>
        }
    });
    view! {
        <article class=style::managed aria-labelledby=labelled_by
            data-testid="channel-package-managed" data-channel-id=id>
            <h3 id=heading><a href=format!("/channels/{id}")><bdi>{row.name}</bdi></a></h3>
            <code>{row.package_id}</code>
            {row.busy.then(|| view! {<p>{tr(TextKey::ChannelProgrammingPending)}</p>})}
            <form class=style::actions method="post" action=ENDPOINT>
                {super::items::link(id)}
                {refresh}
                <a class=btn_class(ButtonVariant::Text)
                    href=format!("/channels?package=detach-{id}#channel-package")
                    data-testid="channel-package-detach">
                    {tr(TextKey::ChannelPackageDetach)}
                </a>
            </form>
        </article>
    }
}

fn detach(row: PackageState) -> impl IntoView {
    view! {
        <div class=style::managed>
            <h3 dir="auto">{row.name}</h3>
            <code>{row.package_id}</code>
            <p id="detach-scope">{tr(TextKey::ChannelPackageDetachScope)}</p>
            <form class=style::actions method="post" action=ENDPOINT>
                <input type="hidden" name="channel_id" value=row.channel_id/>
                <input type="hidden" name="revision" value=row.revision/>
                <button class=btn_class(ButtonVariant::Danger) type="submit"
                    name="action" value="detach" aria-describedby="detach-scope"
                    data-testid="channel-package-detach-confirm">
                    {tr(TextKey::ChannelPackageDetach)}
                </button>
                <a class=btn_class(ButtonVariant::Text) href=MANAGE
                    data-testid="channel-package-detach-cancel">{tr(TextKey::Cancel)}</a>
            </form>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_package_management_limits_refresh_and_separates_detach_review() {
        let owner = Owner::new();
        let render =
            |code, row| owner.with(|| panel(Management::parse(code).unwrap(), vec![row]).to_html());
        let mut row = PackageState {
            channel_id: 7,
            package_id: "station".into(),
            name: "Local".into(),
            sha256: "hidden-digest".into(),
            revision: 3,
            remote: false,
            scheduled: false,
            busy: false,
        };
        let bundled = render("manage", row.clone());
        assert!(bundled.contains("package=items-7#channel-package"));
        assert!(bundled.contains("package=detach-7"));
        assert!(!bundled.contains("channel-package-detach-confirm"));
        assert!(!bundled.contains("channel-package-refresh"));
        assert!(!bundled.contains("channel-package-daily"));
        assert!(!bundled.contains("hidden-digest"));

        row.remote = true;
        let remote = render("manage", row.clone());
        assert!(remote.contains("channel-package-refresh"));
        assert!(remote.contains("daily-on"));
        row.scheduled = true;
        assert!(render("manage", row.clone()).contains("daily-off"));

        row.busy = true;
        assert!(!render("detach-8", row.clone()).contains("method=\"post\""));
        let review = render("detach-7", row);
        assert!(review.contains("channel-package-detach-confirm"));
        assert!(review.contains("name=\"revision\" value=\"3\""));
        assert!(!review.contains("channel-package-refresh"));
    }
}
