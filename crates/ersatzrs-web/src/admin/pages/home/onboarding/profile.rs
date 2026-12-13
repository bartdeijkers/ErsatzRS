//! Native review of the installation profile location. Keep the resolved
//! path visible while passing the user's original portable path to the host.
use leptos::prelude::*;

use super::{setup_document, simple_form, style, POST};
use crate::{
    admin::{
        i18n::{tr, TextKey, UiLanguage},
        ui::primitives::button::{btn_class, ButtonVariant},
    },
    host::setup_profile::{ProfileError, ProfileLocation},
};

pub(super) fn restart() -> impl IntoView {
    view! {
        <section class=style::setup aria-labelledby="setup-title" data-setup-restart>
            <h2 id="setup-title">{tr(TextKey::SetupTitle)}</h2>
            <p role="status">{tr(TextKey::SetupProfilePending)}</p>
            <a href="/">{tr(TextKey::Refresh)}</a>
        </section>
    }
}

pub(super) fn choice(
    revision: u64,
    location: &str,
    result: Result<ProfileLocation, ProfileError>,
) -> impl IntoView {
    let fixed = result.as_ref().is_ok_and(|value| value.fixed);
    let status = match result {
        Ok(inspected) => review(revision, location, inspected).into_any(),
        Err(error) => {
            let key = match error {
                ProfileError::Invalid => TextKey::SetupProfileInvalid,
                ProfileError::Changed => TextKey::SetupProfileChanged,
                ProfileError::Unavailable => TextKey::SetupProfileUnavailable,
            };
            view! { <p role="alert" class=style::alert>{tr(key)}</p> }.into_any()
        }
    };
    let original = location.to_owned();
    view! {
        {status}
        {(!fixed).then(|| view! {
            <form method="post" action=POST class=style::profile_location>
                <input type="hidden" name="revision" value=revision/>
                <label for="setup-profile-location">{tr(TextKey::SetupProfileCustom)}</label>
                <p id="setup-profile-hint">{tr(TextKey::SetupProfilePortable)}</p>
                <div class=style::fields>
                    <input type="text" name="profile_location" id="setup-profile-location"
                        value=original required maxlength="4096" autocomplete="off" spellcheck="false"
                        aria-describedby="setup-profile-hint" placeholder="profile"/>
                    <button type="submit" class=btn_class(ButtonVariant::Text) name="intent" value="profile_check">
                        {tr(TextKey::SetupProfileCheck)}
                    </button>
                </div>
            </form>
        })}
    }
}

fn review(revision: u64, location: &str, inspected: ProfileLocation) -> impl IntoView {
    let title = if inspected.fixed {
        TextKey::SetupProfile
    } else if location.is_empty() {
        TextKey::SetupProfileDefault
    } else {
        TextKey::Location
    };
    let (intent, button, status) = if inspected.fixed {
        (
            "profile_use",
            TextKey::SetupProfileUse,
            TextKey::SetupProfileFixed,
        )
    } else if inspected.existing {
        (
            "profile_use",
            TextKey::SetupProfileUse,
            TextKey::SetupProfileFound,
        )
    } else {
        (
            "profile_create",
            TextKey::SetupProfileCreate,
            TextKey::SetupProfileEmpty,
        )
    };
    let host_revision = inspected.revision;
    let original = location.to_owned();
    let hidden_fields = move || {
        view! {
            <input type="hidden" name="revision" value=revision/>
            <input type="hidden" name="profile_location" value=original.clone()/>
            <input type="hidden" name="profile_revision" value=host_revision/>
        }
    };
    view! {
        <section class=style::instructions aria-labelledby="profile-title">
            <h3 id="profile-title">{tr(title)}</h3>
            {(!inspected.path.is_empty()).then(|| view! {
                <p data-setup-profile-path><bdi>{inspected.path}</bdi></p>
            })}
            <p role="status">{tr(status)}</p>
            {(!inspected.current).then(|| view! { <p>{tr(TextKey::SetupProfileRestart)}</p> })}
            <form method="post" action=POST>
                {hidden_fields()}
                <button type="submit" name="intent" value=intent class=btn_class(ButtonVariant::Secondary)>
                    {tr(button)}
                </button>
            </form>
            {(inspected.existing && !inspected.fixed).then(|| view! {
                <details data-setup-replace class=style::replace>
                    <summary>{tr(TextKey::SetupProfileReplace)}</summary>
                    <form method="post" action=POST>
                        {hidden_fields()}
                        <label>
                            <input type="checkbox" name="confirm_replace" value="yes" required autocomplete="off"/>
                            <span>{tr(TextKey::SetupProfileConfirm)}</span>
                        </label>
                        <button type="submit" name="intent" value="profile_replace" class=btn_class(ButtonVariant::Danger)>
                            {tr(TextKey::SetupProfileReplace)}
                        </button>
                    </form>
                </details>
            })}
        </section>
    }
}

pub(crate) fn profile_document(
    language: UiLanguage,
    dark: bool,
    revision: u64,
    location: &str,
    result: Result<ProfileLocation, ProfileError>,
) -> String {
    setup_document(language, dark, revision, 3, true, || {
        view! {
            {choice(revision, location, result)}
            <footer>
                {simple_form(revision, "back", TextKey::Back)}
                <a href="/">{tr(TextKey::SetupProfileDefault)}</a>
            </footer>
        }
    })
}
