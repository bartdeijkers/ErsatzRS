//! Server-rendered request page (ADR 0146). No script, no external resources.
//!
//! The `jb-*` classes and `--jb-*` custom properties are the theming contract
//! for add-on stylesheets; keep them stable.
use super::display::display_title;
use crate::admin::i18n::{text, TextKey, UiLanguage};
use ersatzrs_domain::jukebox::RequestState;
use ersatzrs_infra::jukebox_viewer::{
    ViewerEdition, ViewerEntry, ViewerHistoryEntry, ViewerReceipt,
};
use ersatzrs_time::{DateTime, Utc};
use leptos::prelude::*;

const BUILTIN_CSS: &str = include_str!("style.css");
// Defaults the video-jukebox add-on ships; the host shows them in the configured UI language.
const PACKAGE_DEFAULT_TITLE: &str = "Video jukebox";
const PACKAGE_DEFAULT_PROMPT: &str = "Enter a three-digit code to request a video.";
/// Seconds between automatic reloads while a request is still on its way.
const REFRESH_SECONDS: &str = "15";

pub(super) struct Frame<'a> {
    pub lang: UiLanguage,
    pub path: &'a str,
    pub theme: Option<String>,
}

impl Frame<'_> {
    fn t(&self, key: TextKey) -> &'static str {
        text(self.lang, key)
    }
    fn heading(&self, edition: Option<&ViewerEdition>) -> (String, Option<String>) {
        let Some(edition) = edition else {
            return (self.t(TextKey::JukeboxPageDefaultTitle).to_owned(), None);
        };
        let title = if edition.title == PACKAGE_DEFAULT_TITLE {
            self.t(TextKey::JukeboxPageDefaultTitle).to_owned()
        } else {
            edition.title.clone()
        };
        let prompt = if edition.prompt == PACKAGE_DEFAULT_PROMPT {
            self.t(TextKey::JukeboxPageDefaultPrompt).to_owned()
        } else {
            edition.prompt.clone()
        };
        (title, Some(prompt))
    }
}

/// What the main column shows between the heading and the catalogue.
pub(super) enum Body<'a> {
    /// Code entry, optionally with a value and a message after a failed attempt.
    Entry {
        code: &'a str,
        error: Option<String>,
    },
    /// Confirmation of one entry before it is submitted.
    Confirm {
        entry: &'a ViewerEntry,
        nonce: String,
    },
    /// No active edition accepts requests.
    Closed,
}

pub(super) struct Receipt<'a> {
    pub receipt: &'a ViewerReceipt,
    pub entry: Option<&'a ViewerEntry>,
}

fn clock(at: DateTime<Utc>) -> String {
    at.with_timezone(&ersatzrs_time::Local)
        .format("%H:%M")
        .to_string()
}

fn live(state: RequestState) -> bool {
    matches!(
        state,
        RequestState::Pending
            | RequestState::Accepted
            | RequestState::Queued
            | RequestState::Playing
    )
}

fn stopped_message(frame: &Frame, state: RequestState, reason: Option<&str>) -> &'static str {
    match (state, reason) {
        (RequestState::Rejected, Some("duplicate_video")) => {
            frame.t(TextKey::JukeboxPageAlreadyQueued)
        }
        (RequestState::Rejected, _) => frame.t(TextKey::JukeboxPageNotApproved),
        (RequestState::Cancelled, _) => frame.t(TextKey::JukeboxPageCancelled),
        (RequestState::Expired, _) => frame.t(TextKey::JukeboxPageExpired),
        (RequestState::Failed, Some("scheduling_retries_exhausted")) => {
            frame.t(TextKey::JukeboxScheduleFailed)
        }
        (RequestState::Failed, Some("completion_unconfirmed")) => {
            frame.t(TextKey::JukeboxUnconfirmed)
        }
        _ => frame.t(TextKey::JukeboxPageFailed),
    }
}

fn waiting_detail(frame: &Frame, receipt: &ViewerReceipt) -> String {
    if receipt.retrying {
        return frame.t(TextKey::JukeboxPageDelayed).to_owned();
    }
    let slot = receipt.scheduled_start.map(|start| {
        frame
            .t(TextKey::JukeboxPageAroundTime)
            .replace("{time}", &clock(start))
    });
    if receipt.cooldown_left > ersatzrs_time::Duration::zero() {
        let minutes = (receipt.cooldown_left.num_seconds() / 60)
            + i64::from(
                receipt.cooldown_left.subsec_nanos() != 0
                    || receipt.cooldown_left.num_seconds() % 60 != 0,
            );
        let wait = frame
            .t(TextKey::JukeboxPageCooling)
            .replace("{minutes}", &minutes.to_string());
        return match slot {
            Some(at) => format!("{at} · {wait}"),
            None => wait,
        };
    }
    slot.unwrap_or_else(|| frame.t(TextKey::JukeboxPageWaitingSlot).to_owned())
}

/// Short state used by the history list.
fn summary(frame: &Frame, entry: &ViewerHistoryEntry) -> String {
    let request = &entry.request;
    match request.state {
        RequestState::Pending => frame.t(TextKey::JukeboxPageWaitingApproval).to_owned(),
        RequestState::Accepted | RequestState::Queued => entry.scheduled_start.map_or_else(
            || frame.t(TextKey::JukeboxPageStepQueued).to_owned(),
            |start| {
                frame
                    .t(TextKey::JukeboxPageAroundTime)
                    .replace("{time}", &clock(start))
            },
        ),
        RequestState::Playing => frame.t(TextKey::JukeboxPagePlayingNow).to_owned(),
        RequestState::Played => frame
            .t(TextKey::JukeboxPagePlayedAt)
            .replace("{time}", &clock(request.updated_at)),
        _ => frame.t(TextKey::JukeboxPageStepStopped).to_owned(),
    }
}

#[derive(Clone, Copy)]
enum Mark {
    Done,
    Current,
    Stopped,
    Todo,
}

impl Mark {
    fn attr(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Current => "current",
            Self::Stopped => "stopped",
            Self::Todo => "todo",
        }
    }
}

fn steps(frame: &Frame, receipt: &ViewerReceipt) -> Vec<(Mark, &'static str, Option<String>)> {
    let request = &receipt.request;
    let received = Some(clock(request.created_at));
    let (received_mark, approved, queued, on_tv) = match request.state {
        RequestState::Pending => (Mark::Current, Mark::Todo, Mark::Todo, Mark::Todo),
        RequestState::Accepted | RequestState::Queued => {
            (Mark::Done, Mark::Done, Mark::Current, Mark::Todo)
        }
        RequestState::Playing => (Mark::Done, Mark::Done, Mark::Done, Mark::Current),
        RequestState::Played => (Mark::Done, Mark::Done, Mark::Done, Mark::Done),
        RequestState::Failed => {
            return vec![
                (
                    Mark::Done,
                    frame.t(TextKey::JukeboxPageStepReceived),
                    received,
                ),
                (Mark::Done, frame.t(TextKey::JukeboxPageStepApproved), None),
                (
                    Mark::Stopped,
                    frame.t(TextKey::JukeboxPageStepStopped),
                    Some(
                        stopped_message(frame, request.state, request.reason.as_deref()).to_owned(),
                    ),
                ),
            ];
        }
        _ => {
            return vec![
                (
                    Mark::Done,
                    frame.t(TextKey::JukeboxPageStepReceived),
                    received,
                ),
                (
                    Mark::Stopped,
                    frame.t(TextKey::JukeboxPageStepStopped),
                    Some(
                        stopped_message(frame, request.state, request.reason.as_deref()).to_owned(),
                    ),
                ),
            ];
        }
    };
    let received_detail = if matches!(request.state, RequestState::Pending) {
        Some(frame.t(TextKey::JukeboxPageWaitingApproval).to_owned())
    } else {
        received
    };
    let queued_detail = matches!(queued, Mark::Current).then(|| waiting_detail(frame, receipt));
    let tv_detail = match request.state {
        RequestState::Playing => Some(frame.t(TextKey::JukeboxPagePlayingNow).to_owned()),
        RequestState::Played => Some(
            frame
                .t(TextKey::JukeboxPagePlayedAt)
                .replace("{time}", &clock(request.updated_at)),
        ),
        _ => None,
    };
    vec![
        (
            received_mark,
            frame.t(TextKey::JukeboxPageStepReceived),
            received_detail,
        ),
        (approved, frame.t(TextKey::JukeboxPageStepApproved), None),
        (
            queued,
            frame.t(TextKey::JukeboxPageStepQueued),
            queued_detail,
        ),
        (on_tv, frame.t(TextKey::JukeboxPageStepOnTv), tv_detail),
    ]
}

fn status_view(frame: &Frame, receipt: &Receipt) -> AnyView {
    let request = &receipt.receipt.request;
    let artist = receipt.entry.map_or_default(|e| e.artist.clone());
    let title = receipt.entry.map_or_else(
        || receipt.receipt.title.clone(),
        |e| display_title(&e.title, &e.artist),
    );
    let label = match receipt.entry {
        Some(entry) => format!(
            "{} · {}",
            frame.t(TextKey::JukeboxPageYourRequest),
            frame
                .t(TextKey::JukeboxPageCodeNumber)
                .replace("{code}", &entry.code)
        ),
        None => frame.t(TextKey::JukeboxPageYourRequest).to_owned(),
    };
    let rows = steps(frame, receipt.receipt)
        .into_iter()
        .map(|(mark, name, detail)| {
            let current = matches!(mark, Mark::Current | Mark::Stopped).then_some("step");
            view! {
                <li class="jb-step" data-step=mark.attr() aria-current=current>
                    <span class="jb-step-mark" aria-hidden="true"></span>
                    <span class="jb-step-text">
                        <span class="jb-step-label">{name}</span>
                        {detail.map(|d| view! { <span class="jb-step-detail">{d}</span> })}
                    </span>
                </li>
            }
        })
        .collect_view();
    let refresh = live(request.state).then(|| {
        view! {
            <p class="jb-note">
                {frame.t(TextKey::JukeboxPageAutoRefresh)}" "
                <a href=format!("?request={}", request.id)>{frame.t(TextKey::JukeboxPageUpdateNow)}</a>
            </p>
        }
    });
    view! {
        <section class="jb-status" aria-labelledby="jb-status-label" data-state=format!("{:?}", request.state).to_lowercase()>
            <div>
                <h2 class="jb-status-label" id="jb-status-label">{label}</h2>
                <p class="jb-status-title">{title}</p>
                {(!artist.is_empty()).then(|| view! { <p class="jb-status-artist">{artist}</p> })}
            </div>
            <ol class="jb-steps">{rows}</ol>
            {refresh}
        </section>
    }
    .into_any()
}

fn entry_form(frame: &Frame, code: &str, error: Option<String>, label: &'static str) -> AnyView {
    let described = if error.is_some() {
        "jb-code-hint jb-code-error"
    } else {
        "jb-code-hint"
    };
    let invalid = error.is_some().then_some("true");
    view! {
        <form class="jb-code-form" method="get" action=frame.path.to_owned()>
            <label class="jb-code-label" for="jb-code">{label}</label>
            <div class="jb-code-row">
                <input class="jb-code-input" id="jb-code" name="code" type="text" inputmode="numeric"
                    pattern="[0-9]{3}" maxlength="3" autocomplete="off" required="" value=code.to_owned()
                    aria-describedby=described aria-invalid=invalid/>
                <button class="jb-button" type="submit">{frame.t(TextKey::JukeboxPageContinue)}</button>
            </div>
            <p class="jb-hint" id="jb-code-hint">{frame.t(TextKey::JukeboxPageCodeHint)}</p>
            {error.map(|e| view! { <p class="jb-error" id="jb-code-error" role="alert">{e}</p> })}
        </form>
    }
    .into_any()
}

fn confirm_view(
    frame: &Frame,
    edition: &ViewerEdition,
    entry: &ViewerEntry,
    nonce: String,
) -> AnyView {
    let title = display_title(&entry.title, &entry.artist);
    view! {
        <section class="jb-confirm" aria-labelledby="jb-confirm-heading">
            <h2 class="jb-confirm-heading" id="jb-confirm-heading">{frame.t(TextKey::JukeboxPageConfirmHeading)}</h2>
            <p class="jb-confirm-code">{entry.code.clone()}</p>
            <p class="jb-confirm-title">{title}</p>
            {(!entry.artist.is_empty()).then(|| view! { <p class="jb-confirm-artist">{entry.artist.clone()}</p> })}
            <form method="post" action=frame.path.to_owned()>
                <input type="hidden" name="generation" value=edition.generation.clone()/>
                <input type="hidden" name="nonce" value=nonce/>
                <input type="hidden" name="code" value=entry.code.clone()/>
                <button class="jb-button" type="submit">{frame.t(TextKey::JukeboxPageConfirmRequest)}</button>
            </form>
            <a class="jb-button-secondary" href=frame.path.to_owned()>{frame.t(TextKey::JukeboxPageOtherCode)}</a>
        </section>
    }
    .into_any()
}

fn history_view(
    frame: &Frame,
    edition: Option<&ViewerEdition>,
    history: &[&ViewerHistoryEntry],
) -> AnyView {
    let rows = history
        .iter()
        .map(|item| {
            let entry = edition.and_then(|e| e.entries.iter().find(|x| x.media_item_id == item.request.media_item_id));
            let (title, artist) = entry.map_or_else(
                || (format!("#{}", item.request.media_item_id), String::new()),
                |e| (display_title(&e.title, &e.artist), e.artist.clone()),
            );
            view! {
                <li class="jb-history-entry">
                    <span class="jb-entry-text">
                        <span class="jb-entry-title">{title}</span>
                        {(!artist.is_empty()).then(|| view! { <span class="jb-entry-artist">{artist}</span> })}
                    </span>
                    <a class="jb-history-state" href=format!("?request={}", item.request.id)>{summary(frame, item)}</a>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="jb-history" aria-labelledby="jb-history-title">
            <h2 class="jb-section-title" id="jb-history-title">{frame.t(TextKey::JukeboxPageYourRequests)}</h2>
            <ul class="jb-list">{rows}</ul>
        </section>
    }
    .into_any()
}

fn catalogue_view(frame: &Frame, edition: &ViewerEdition) -> AnyView {
    let heading = if edition.collection_name.is_empty() {
        frame.t(TextKey::JukeboxPageAvailableVideos).to_owned()
    } else {
        edition.collection_name.clone()
    };
    let rows = edition
        .entries
        .iter()
        .map(|entry| {
            let title = display_title(&entry.title, &entry.artist);
            let artist = entry.artist.clone();
            view! {
                <li class="jb-entry">
                    <span class="jb-entry-code">{entry.code.clone()}</span>
                    <span class="jb-entry-text">
                        <span class="jb-entry-title">{title}</span>
                        {(!artist.is_empty()).then(|| view! { <span class="jb-entry-artist">{artist}</span> })}
                    </span>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="jb-catalogue" id="codes" aria-labelledby="jb-catalogue-title">
            <h2 class="jb-section-title" id="jb-catalogue-title">{heading}</h2>
            <ul class="jb-list">{rows}</ul>
        </section>
    }
    .into_any()
}

/// Render the complete request page.
pub(super) fn document(
    frame: &Frame,
    edition: Option<&ViewerEdition>,
    body: Body,
    receipt: Option<&Receipt>,
    history: &[ViewerHistoryEntry],
) -> String {
    let (title, prompt) = frame.heading(edition);
    let refresh = receipt.filter(|r| live(r.receipt.request.state)).map(|r| {
        if r.receipt.request.state == RequestState::Accepted
            && !r.receipt.retrying
            && r.receipt.cooldown_left.is_zero()
            && Utc::now() - r.receipt.request.created_at < ersatzrs_time::Duration::seconds(30)
        {
            "3"
        } else {
            REFRESH_SECONDS
        }
    });
    let confirming = matches!(body, Body::Confirm { .. });
    let status = receipt.map(|r| status_view(frame, r));
    let middle = match (body, edition) {
        (Body::Confirm { entry, nonce }, Some(edition)) => {
            confirm_view(frame, edition, entry, nonce)
        }
        (Body::Entry { code, error }, Some(_)) => {
            let label = if receipt.is_some() {
                frame.t(TextKey::JukeboxPageRequestAnother)
            } else {
                frame.t(TextKey::JukeboxPageCodeLabel)
            };
            entry_form(frame, code, error, label)
        }
        _ => view! { <p class="jb-closed">{frame.t(TextKey::JukeboxPageClosed)}</p> }.into_any(),
    };
    let current = receipt.map(|r| r.receipt.request.id);
    let others: Vec<&ViewerHistoryEntry> = history
        .iter()
        .filter(|h| Some(h.request.id) != current)
        .collect();
    let history =
        (!confirming && !others.is_empty()).then(|| history_view(frame, edition, &others));
    let catalogue = (!confirming)
        .then(|| edition.map(|e| catalogue_view(frame, e)))
        .flatten();
    let theme = frame.theme.clone();
    let doc = view! {
        <html lang=frame.lang.code().to_owned()>
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                {refresh.map(|seconds| view! { <meta http-equiv="refresh" content=seconds/> })}
                <title>{title.clone()}</title>
                <style inner_html=BUILTIN_CSS></style>
                {theme.map(|css| view! { <style inner_html=css></style> })}
            </head>
            <body class="jb-page">
                <main class="jb-main">
                    <header class="jb-header">
                        <h1 class="jb-title">{title}</h1>
                        {(!confirming).then(|| prompt.map(|p| view! { <p class="jb-prompt">{p}</p> })).flatten()}
                    </header>
                    {status}
                    {middle}
                    {history}
                    {catalogue}
                </main>
            </body>
        </html>
    };
    format!("<!doctype html>{}", doc.to_html())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ersatzrs_domain::jukebox::VideoRequest;

    fn edition() -> ViewerEdition {
        ViewerEdition {
            generation: "g".into(),
            collection_name: "The Box".into(),
            title: "Video jukebox".into(),
            prompt: "Enter a three-digit code to request a video.".into(),
            entries: vec![ViewerEntry {
                code: "006".into(),
                media_item_id: 46,
                title: "Again (Official Video)".into(),
                artist: "Alice in Chains".into(),
            }],
        }
    }

    fn receipt(state: RequestState, reason: Option<&str>) -> ViewerReceipt {
        let now = Utc::now();
        ViewerReceipt {
            request: VideoRequest {
                id: 12,
                channel_id: 1,
                media_item_id: 46,
                state,
                queue_position: None,
                created_at: now,
                updated_at: now,
                expires_at: now,
                reason: reason.map(str::to_owned),
            },
            title: "Again (Official Video)".into(),
            scheduled_start: None,
            retrying: false,
            cooldown_left: ersatzrs_time::Duration::zero(),
        }
    }

    fn render(lang: UiLanguage, state: RequestState, reason: Option<&str>) -> String {
        let edition = edition();
        let receipt = receipt(state, reason);
        let frame = Frame {
            lang,
            path: "/jukebox/watch/1",
            theme: None,
        };
        let shown = Receipt {
            receipt: &receipt,
            entry: edition.entries.first(),
        };
        document(
            &frame,
            Some(&edition),
            Body::Entry {
                code: "",
                error: None,
            },
            Some(&shown),
            &[],
        )
    }

    #[test]
    fn receipt_distinguishes_planning_delay_cooldown_and_missing_confirmation() {
        let lang = UiLanguage::Dutch;
        let frame = Frame {
            lang,
            path: "/jukebox/watch/1",
            theme: None,
        };
        let accepted = render(lang, RequestState::Accepted, None);
        assert!(accepted.contains(r#"content="3""#));
        let mut queued = receipt(RequestState::Queued, None);
        queued.scheduled_start = Some(Utc::now() + ersatzrs_time::Duration::minutes(5));
        queued.cooldown_left = ersatzrs_time::Duration::seconds(61);
        let detail = waiting_detail(&frame, &queued);
        assert!(detail.contains("Op tv rond") && detail.contains("Nog 2 min"));
        queued.retrying = true;
        assert_eq!(
            waiting_detail(&frame, &queued),
            frame.t(TextKey::JukeboxPageDelayed)
        );
        for (reason, key) in [
            (
                "scheduling_retries_exhausted",
                TextKey::JukeboxScheduleFailed,
            ),
            ("completion_unconfirmed", TextKey::JukeboxUnconfirmed),
        ] {
            let failed = render(lang, RequestState::Failed, Some(reason));
            assert!(failed.contains(frame.t(key)));
            assert!(!failed.contains(reason));
        }
    }

    #[test]
    fn status_reports_steps_in_plain_words_and_refreshes_only_while_live() {
        let queued = render(UiLanguage::Dutch, RequestState::Queued, None);
        assert!(queued.contains("Je verzoek · Code 006"), "{queued}");
        assert!(queued.contains(r#"data-step="current""#));
        assert!(queued.contains("Wacht op een vrije plek"));
        assert!(queued.contains(r#"http-equiv="refresh""#));
        assert!(!queued.contains("Queued"), "no internal state names");

        let rejected = render(
            UiLanguage::Dutch,
            RequestState::Rejected,
            Some("duplicate_video"),
        );
        assert!(rejected.contains("Deze video staat al in de wachtrij."));
        assert!(rejected.contains(r#"data-step="stopped""#));
        assert!(!rejected.contains("duplicate"));
        assert!(!rejected.contains(r#"http-equiv="refresh""#));

        let played = render(UiLanguage::English, RequestState::Played, None);
        assert!(played.contains("Played at "));
        assert!(!played.contains(r#"data-step="current""#));
        assert!(!played.contains(r#"http-equiv="refresh""#));
    }

    #[test]
    fn every_language_renders_every_state_without_placeholders() {
        for definition in crate::admin::languages::LANGUAGES {
            let lang = UiLanguage::from_config(definition.code);
            for state in [
                RequestState::Pending,
                RequestState::Accepted,
                RequestState::Queued,
                RequestState::Playing,
                RequestState::Played,
                RequestState::Rejected,
                RequestState::Cancelled,
                RequestState::Expired,
                RequestState::Failed,
            ] {
                let html = render(lang, state, None);
                assert!(
                    !html.contains("{time}") && !html.contains("{code}"),
                    "{}: {state:?}",
                    definition.code
                );
            }
        }
    }
}
