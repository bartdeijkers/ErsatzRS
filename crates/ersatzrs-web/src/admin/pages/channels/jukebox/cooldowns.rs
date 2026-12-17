//! Saved repeat intervals and their provenance on the no-JavaScript collection editor.
use super::{codes::identity, style, tr, TextKey};
use crate::admin::ui::primitives::button::{btn_class, ButtonVariant};
use ersatzrs_addon_contract::MAX_JUKEBOX_COOLDOWN_MINUTES;
use leptos::prelude::*;

#[derive(Clone, Copy)]
pub(crate) struct Field {
    saved: Option<u32>,
    effective: u32,
    source: TextKey,
}

pub(crate) struct Editor {
    video: Field,
    artist: Field,
    overrides: std::collections::BTreeMap<i64, u32>,
}

impl Editor {
    pub(super) fn interval(&self, id: i64) -> (String, bool) {
        let value = self.item(id);
        (format!("{} min", value.effective), value.saved.is_some())
    }

    pub(super) fn default_interval(&self) -> String {
        self.video.description()
    }

    #[cfg(feature = "ssr")]
    pub(crate) fn from_policy(
        policy: &ersatzrs_infra::jukebox_cooldowns::CollectionCooldowns,
    ) -> Self {
        let collection = policy.effective(None);
        let collection_field = |saved: Option<u32>, addon: Option<u32>, effective| Field {
            saved,
            effective,
            source: if saved.is_some() {
                TextKey::Collection
            } else if addon.is_some() {
                TextKey::Addon
            } else {
                TextKey::JukeboxBuiltinDefault
            },
        };
        let video = collection_field(
            policy.collection_video,
            policy.addon_video,
            collection.video_minutes,
        );
        let artist = collection_field(
            policy.collection_artist,
            policy.addon_artist,
            collection.artist_minutes,
        );
        Self {
            video,
            artist,
            overrides: policy.items.clone(),
        }
    }
}

impl Editor {
    pub(super) fn item(&self, id: i64) -> Field {
        let saved = self.overrides.get(&id).copied();
        Field {
            saved,
            effective: saved.unwrap_or(self.video.effective),
            source: if saved.is_some() {
                TextKey::ItemOverride
            } else {
                self.video.source
            },
        }
    }
}

impl Field {
    pub(super) fn description(self) -> String {
        tr(TextKey::JukeboxCooldownEffective)
            .replace("{minutes}", &self.effective.to_string())
            .replace("{source}", tr(self.source))
    }
}

fn display(value: Option<u32>) -> String {
    value.map_or_else(String::new, |minutes| minutes.to_string())
}

fn field(
    id: &'static str,
    name: &'static str,
    label: TextKey,
    hint_id: &'static str,
    value: Field,
) -> impl IntoView {
    let description_id = format!("{id}-effective");
    let described_by = format!("{hint_id} {description_id}");
    let effective = value.description();
    view! {
        <div class=style::field>
            <label class=style::label for=id>{tr(label)}</label>
            <input type="hidden" name=format!("expected_{name}") value=display(value.saved)/>
            <input class=style::input id=id type="number" inputmode="numeric" name=name min="0"
                max=MAX_JUKEBOX_COOLDOWN_MINUTES.to_string() step="1" value=display(value.saved) aria-describedby=described_by/>
            <small id=description_id class=style::helper>{effective}</small>
        </div>
    }
}

pub(super) fn feedback(result: &str) -> AnyView {
    match result {
        "saved" => view! {<p role="status">{tr(TextKey::Saved)}</p>}.into_any(),
        "invalid" | "changed" | "unavailable" => {
            let key = match result {
                "invalid" => TextKey::JukeboxCooldownInvalid,
                "changed" => TextKey::AddonWorkspaceSaveConflict,
                _ => TextKey::JukeboxUnavailable,
            };
            view! {<p role="alert" class=style::form_error>{tr(key).replace("{max}", &MAX_JUKEBOX_COOLDOWN_MINUTES.to_string())}</p>}.into_any()
        }
        _ => ().into_any(),
    }
}

pub(super) fn collection_form(
    id: i64,
    generation: &str,
    values: &Editor,
    result: &str,
    dedicated: bool,
) -> impl IntoView {
    view! {
        <form id="collection-cooldowns" method="post" action="/admin-api/collections/jukebox/cooldowns" aria-labelledby="collection-cooldowns-title">
            <h3 id="collection-cooldowns-title">{tr(TextKey::JukeboxCooldowns)}</h3>
            <input type="hidden" name="dedicated" value=dedicated.to_string()/>
            {feedback(result)}
            <p id="collection-cooldown-hint">{tr(TextKey::JukeboxCooldownHint)}</p>
            {identity(id,generation.to_owned())}
            {field("collection-video-minutes", "video_minutes", TextKey::JukeboxVideoMinutes, "collection-cooldown-hint", values.video)}
            {field("collection-artist-minutes", "artist_minutes", TextKey::JukeboxArtistMinutes, "collection-cooldown-hint", values.artist)}
            <button type="submit" class=btn_class(ButtonVariant::Primary)>{tr(TextKey::Save)}</button>
        </form>
    }
}

pub(super) fn item_form(
    id: i64,
    generation: &str,
    media: i64,
    title: &str,
    video: Field,
    result: &str,
) -> impl IntoView {
    view! {
        <form id="item-cooldown" method="post" action="/admin-api/collections/jukebox/item-cooldown" aria-labelledby="item-cooldown-title">
            <h4 id="item-cooldown-title">{tr(TextKey::JukeboxCooldowns)}" · "{title.to_owned()}</h4>
            {feedback(result)}
            <p id="item-cooldown-hint">{tr(TextKey::JukeboxCooldownHint)}</p>
            {identity(id,generation.to_owned())}
            <input type="hidden" name="media_id" value=media.to_string()/>
            {field("item-video-minutes", "video_minutes", TextKey::JukeboxVideoMinutes, "item-cooldown-hint", video)}
            <button type="submit" class=btn_class(ButtonVariant::Primary)>{tr(TextKey::Save)}</button>
        </form>
    }
}

#[cfg(test)]
impl Editor {
    pub(super) fn fixture() -> Self {
        Editor {
            video: Field {
                saved: Some(12),
                effective: 12,
                source: TextKey::Collection,
            },
            artist: Field {
                saved: None,
                effective: 15,
                source: TextKey::Addon,
            },
            overrides: [(98, 3)].into_iter().collect(),
        }
    }
}
