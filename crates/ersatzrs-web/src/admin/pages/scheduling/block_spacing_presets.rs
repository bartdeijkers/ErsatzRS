//! Native forms for reusable rules. Saving a preset never submits a Block draft.
use super::{escape_html, smart_shuffle_hidden_fields_html, style, SPACING_RULES};
use crate::admin::i18n::{tr, TextKey};
use crate::admin::server_fns::blocks::SpacingPresetForm;
use crate::admin::server_fns::blocks::{BlockEditorOptions, BlockItemForm};
use crate::admin::server_fns::schedules::SmartShuffleForm;
use leptos::prelude::*;
use std::fmt::Write as _;

pub(super) fn editor(
    block: i64,
    selected: &str,
    presets: &[SpacingPresetForm],
    error: bool,
) -> AnyView {
    let entry = selected
        .parse::<i64>()
        .ok()
        .and_then(|id| presets.iter().find(|p| p.id == id));
    let form = entry.map_or_else(
        || SmartShuffleForm {
            after_items: 2,
            rules: vec!["artist".into()],
            ..Default::default()
        },
        |p| p.rules.clone(),
    );
    let base = format!("/blocks/{block}");
    let choices = presets
        .iter()
        .map(|p| {
            let href = format!("{base}?spacing={}", p.id);
            view! { <li><a href=href rel="external">{p.name.clone()}</a></li> }
        })
        .collect_view();
    view! {
        <section class=style::content>
            <h1>{tr(TextKey::SharedSpacingPresets)}</h1>
            <a href=base.clone() rel="external">{tr(TextKey::Back)}</a>
            <ul>{choices}</ul>
            <a href=format!("{base}?spacing=new") rel="external">{tr(TextKey::Add)}</a>
            <p>{tr(TextKey::SharedSpacingHelp)}</p>
            {error.then(|| view! {<p role="alert">{tr(TextKey::ScheduleSaveFailed)}</p>})}
            <form method="post" action="/admin-api/blocks/spacing-presets/save" class=style::fallback_form>
                <input type="hidden" name="block" value=block/>
                {entry.map(|p| view! {
                    <input type="hidden" name="id" value=p.id/>
                    <input type="hidden" name="revision" value=p.revision/>
                })}
                <label class=style::field>{tr(TextKey::Name)}
                    <input class=style::input name="name" required maxlength="100" value=entry.map_or("", |p|p.name.as_str()).to_owned()/>
                </label>
                <label class=style::field>{tr(TextKey::SmartShuffleScope)}
                    <select class=style::select name="scope">
                        {[("playout",TextKey::SmartShuffleScopePlayout),("schedule_item",TextKey::SmartShuffleScopeScheduleItem),("content_source",TextKey::SmartShuffleScopeContentSource)].into_iter().map(|(key,label)|view!{
                            <option value=key selected=form.scope==key>{tr(label)}</option>
                        }).collect_view()}
                    </select>
                </label>
                <label class=style::field>{tr(TextKey::SmartShuffleAfterItems)}
                    <input class=style::input type="number" min="0" required name="after_items" value=form.after_items/>
                </label>
                <label class=style::field>{tr(TextKey::SmartShuffleAfterDurationMinutes)}
                    <input class=style::input type="number" min="0" required name="minutes" value=form.after_duration_minutes/>
                </label>
                <label><input type="checkbox" name="filler" checked=form.include_filler/>" "{tr(TextKey::SmartShuffleIncludeFiller)}</label>
                <fieldset><legend>{tr(TextKey::SmartShuffle)}</legend>
                    {SPACING_RULES.into_iter().map(|(key,label)| view!{
                        <label class=style::rule_option><input type="checkbox" name="rule" value=key checked=form.rules.iter().any(|r| r==key)/>{tr(label)}</label>
                    }).collect_view()}
                </fieldset>
                <label class=style::field>{tr(TextKey::SmartShuffleFilterRules)}
                    <textarea name="filter_rules">{form.filter_rules}</textarea>
                </label>
                <button class=style::btn_primary type="submit">{tr(TextKey::Save)}</button>
            </form>
        </section>
    }.into_any()
}

pub(super) fn fallback_selection(item: &BlockItemForm, options: &BlockEditorOptions) -> String {
    if options.spacing_presets.is_empty() {
        return smart_shuffle_hidden_fields_html(item, true);
    }
    let mut html = smart_shuffle_hidden_fields_html(item, false);
    let current = &item.smart_shuffle.preset;
    let _ = write!(
        html,
        r#"<label>{}<select name="item_smart_shuffle_preset">"#,
        tr(TextKey::SmartShufflePreset)
    );
    for (key, label) in [
        ("off", TextKey::Off),
        ("light", TextKey::Light),
        ("balanced", TextKey::Balanced),
        ("custom", TextKey::Custom),
    ] {
        if key == "custom" && current != key {
            continue;
        }
        let _ = write!(
            html,
            "<option value=\"{key}\"{}>{}</option>",
            if current == key { " selected" } else { "" },
            tr(label)
        );
    }
    for p in &options.spacing_presets {
        let value = format!("named:{}", p.id);
        let _ = write!(
            html,
            "<option value=\"{value}\"{}>{}</option>",
            if current == &value { " selected" } else { "" },
            escape_html(&p.name)
        );
    }
    html.push_str("</select></label>");
    html
}
