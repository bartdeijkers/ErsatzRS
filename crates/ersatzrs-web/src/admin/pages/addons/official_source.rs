use ersatzrs_domain::official_addons::{OfficialAddonSource, OfficialSourceState};
use leptos::prelude::*;

use super::{refresh_timestamp, sources::browse_url, status_badge, style};
use crate::admin::i18n::{tr, TextKey};
use crate::admin::ui::primitives::button::{btn_class, ButtonVariant};

pub(super) fn controls(
    source: OfficialAddonSource,
    result: &str,
    offers: Option<(String, usize)>,
) -> impl IntoView {
    let active = source.state == OfficialSourceState::Active;
    let pending = source.state == OfficialSourceState::Pending;
    let local_owner = source
        .owner_kind
        .as_deref()
        .filter(|kind| *kind != "official");
    let show_last_download = !active && !pending && source.downloaded && source.version.is_some();
    let browse = offers
        .as_ref()
        .filter(|_| source.enabled)
        .map(|(id, _)| browse_url(id));
    let count = offers.map_or(0, |(_, count)| count);
    let refresh = refresh_controls(&source, browse);
    let confirm_removal = result == "confirm-remove" && active;
    let action = if active {
        if source.enabled {
            "disable"
        } else {
            "enable"
        }
    } else {
        "adopt"
    };
    let action_label = match (active, source.enabled) {
        (true, true) => TextKey::Disable,
        (true, false) => TextKey::Enable,
        (false, _) => TextKey::AdoptOfficialSource,
    };
    let error = match result {
        "changed" => Some(TextKey::OfficialSourceChanged),
        "conflict" => Some(TextKey::OfficialSourceConflict),
        "unavailable" => Some(TextKey::OfficialSourceFailed),
        _ => None,
    };
    view! {
        <section id="official-source" tabindex="-1" class=style::source_panel aria-labelledby="official-source-heading">
            <h2 id="official-source-heading" class=style::section_heading>{tr(TextKey::OfficialSource)}</h2>
            <p role="status" hidden=result != "saved">{tr(TextKey::Saved)}</p>
            <p role="status" hidden=result != "requested">{tr(TextKey::OfficialCheckRequested)}</p>
            <p role="alert" hidden=error.is_none()>{error.map(tr)}</p>
            <p role="alert" hidden=!pending>{tr(TextKey::OfficialSourcePending)}</p>
            <div hidden=!active>
                {status_badge(if source.enabled { "enabled" } else { "disabled" })}
                <dl class=style::source_facts>
                    <dt>{tr(TextKey::Version)}</dt><dd>{source.version.clone()}" · "
                        {tr(if source.downloaded { TextKey::OfficialCatalogDownloaded } else { TextKey::OfficialCatalogBundled })}</dd>
                    <dt>{tr(TextKey::AvailableAddons)}</dt><dd>{count}</dd>
                </dl>
                {refresh}
            </div>
            <p hidden=active || pending>{tr(TextKey::OfficialSourceAdoptHelp)}</p>
            <p hidden=!show_last_download>
                {tr(TextKey::OfficialLastDownloaded)}" "{source.version}
            </p>
            <p hidden=active || pending || local_owner.is_none()>
                {tr(TextKey::OfficialSourceOwnedHelp)}" "
                {local_owner.map(status_badge)}
            </p>
            <form method="post" action="/admin-api/addons/official-source" aria-labelledby="official-source-heading">
                <input type="hidden" name="expected_owner" value=source.owner_token/>
                <div hidden=pending || confirm_removal>
                    <button class=btn_class(ButtonVariant::Secondary) type="submit" name="action" value=action>
                        {tr(action_label)}
                    </button>
                    <span hidden=!active>
                        " "<a href="/settings/addons?view=sources&official=confirm-remove#official-source">{tr(TextKey::FileRemoveSource)}</a>
                    </span>
                </div>
                <div hidden=!confirm_removal>
                    <p>{tr(TextKey::OfficialSourceRemovalHelp)}</p>
                    <button type="submit" class=btn_class(ButtonVariant::Danger) name="action" value="remove">{tr(TextKey::FileRemoveSource)}</button>
                    " "<a href="/settings/addons?view=sources#official-source">{tr(TextKey::Cancel)}</a>
                </div>
            </form>
        </section>
    }
}

fn refresh_controls(source: &OfficialAddonSource, browse: Option<String>) -> impl IntoView + use<> {
    let owner_token = source.owner_token.clone();
    let policy_token = owner_token.clone();
    let last_attempt = refresh_timestamp(source.last_attempt.as_deref());
    let last_success = refresh_timestamp(source.last_success.as_deref());
    let next_attempt = source
        .next_attempt
        .as_deref()
        .map(|value| refresh_timestamp(Some(value)));
    let error = source.refresh_error.clone();
    let no_error = error.is_none();
    let no_next_attempt = next_attempt.is_none();
    let unavailable = !source.enabled;
    let busy = source.checking || source.manual_pending;

    view! {
        <form method="post" class=style::policy_bar action="/admin-api/addons/official-source/automatic">
            <input type="hidden" name="expected_owner" value=policy_token/>
            <div><label for="official-auto">
                <input type="checkbox" role="switch" id="official-auto" name="automatic" value="true"
                    checked=source.automatic_updates disabled=unavailable aria-describedby="official-auto-help"/>
                " " {tr(TextKey::OfficialAutoLabel)}
            </label>
            <p id="official-auto-help" class=style::section_help>{tr(TextKey::OfficialAutoHelp)}</p></div>
            <button type="submit" class=btn_class(ButtonVariant::Secondary) disabled=unavailable>{tr(TextKey::Save)}</button>
        </form>
        <dl class=style::source_facts>
            <dt>{tr(TextKey::OfficialLastAttempt)}</dt><dd>{last_attempt}</dd>
            <dt>{tr(TextKey::OfficialLastSuccess)}</dt><dd>{last_success}</dd>
            <dt hidden=no_next_attempt>{tr(TextKey::OfficialNextCheck)}</dt>
            <dd hidden=no_next_attempt>{next_attempt}</dd>
        </dl>
        <p role="status" hidden=!busy>{tr(if source.checking { TextKey::OfficialChecking } else { TextKey::OfficialCheckQueued })}</p>
        <p class=style::source_notice hidden=no_error>
            {tr(TextKey::OfficialCheckFailed)} " " <code>{error}</code>
        </p>
        <div class=style::section_actions>
        {browse.map(|href| view! { <a class=btn_class(ButtonVariant::Primary) href=href>{tr(TextKey::BrowseAddons)}</a> })}
        <form method="post" action="/admin-api/addons/official-source">
            <input type="hidden" name="expected_owner" value=owner_token/>
            <button class=btn_class(ButtonVariant::Secondary) type="submit" name="action" value="check_now"
                disabled=unavailable || busy>{tr(if no_error { TextKey::CheckForUpdates } else { TextKey::Retry })}</button>
        </form>
        </div>
    }
}
