use leptos::prelude::*;

use crate::admin::i18n::{health_summary, tr, TextKey};
use crate::admin::ui::primitives::icon::{Icon, IconName};

use super::style;

#[component]
pub(super) fn PlayoutWarningBadge() -> impl IntoView {
    let count = load_playout_warning_count_initial();
    let state = if count.is_ok() { "ready" } else { "error" };
    let label = format!(
        "{} · {} · {}",
        tr(TextKey::Playouts),
        tr(TextKey::Warning),
        count
            .as_ref()
            .map_or_else(|_| tr(TextKey::NotAvailable).to_owned(), u32::to_string)
    );
    let title = label.clone();
    let hidden = matches!(count, Ok(0));
    let text = count.map_or_else(|_| "?".to_owned(), |value| value.to_string());

    view! {
        <span class=style::nav_badges title=title>
            <span class=style::badge_description>{label}</span>
            <span
                data-state=state
                class=style::nav_badge_warning
                data-playout-warning-badge
                aria-hidden="true"
                hidden=hidden
            >
                <Icon name=IconName::Warning/>{text}
            </span>
        </span>
    }
}

#[component]
pub(super) fn HealthBadge() -> impl IntoView {
    let counts = load_health_counts_initial();
    let state = if counts.is_ok() { "ready" } else { "error" };
    let label = counts.as_ref().map_or_else(
        |_| tr(TextKey::NotAvailable).to_owned(),
        |&(errors, warnings)| health_summary(errors, warnings),
    );
    let title = label.clone();
    // Failed counts are unknown. Only a successful zero should look clear.
    let hide_errors = matches!(counts, Ok((0, _)));
    let hide_warnings = !matches!(counts, Ok((0, 1..)));
    let (error_text, warning_text) = match counts {
        Ok((errors, warnings)) => (errors.to_string(), warnings.to_string()),
        Err(_) => ("?".to_owned(), String::new()),
    };

    view! {
        <span class=style::nav_badges data-health-badges data-state=state title=title>
            <span class=style::badge_description>{label}</span>
            <span class=style::nav_badge_error data-health-error-badge aria-hidden="true" hidden=hide_errors>
                <Icon name=IconName::Error/>{error_text}
            </span>
            <span class=style::nav_badge_warning data-health-warning-badge aria-hidden="true" hidden=hide_warnings>
                <Icon name=IconName::Warning/>{warning_text}
            </span>
        </span>
    }
}

fn load_playout_warning_count_initial() -> Result<u32, String> {
    #[cfg(feature = "ssr")]
    {
        use crate::host::state::AppState;

        let state = use_context::<AppState>()
            .ok_or_else(|| "admin application context is unavailable".to_owned())?;
        let application = state.application.clone();
        let count = async move { application.count_playout_warnings().await };

        match tokio::runtime::Handle::try_current() {
            Ok(handle) => tokio::task::block_in_place(|| handle.block_on(count))
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        }
    }

    #[cfg(not(feature = "ssr"))]
    {
        Ok(0)
    }
}

fn load_health_counts_initial() -> Result<(u32, u32), String> {
    #[cfg(feature = "ssr")]
    {
        use crate::host::state::AppState;
        let state = use_context::<AppState>()
            .ok_or_else(|| "admin application context is unavailable".to_owned())?;
        let application = state.application.clone();
        let counts = async move { application.admin_health_issue_counts().await };

        match tokio::runtime::Handle::try_current() {
            Ok(handle) => tokio::task::block_in_place(|| handle.block_on(counts))
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        }
    }

    #[cfg(not(feature = "ssr"))]
    {
        Ok((0, 0))
    }
}
