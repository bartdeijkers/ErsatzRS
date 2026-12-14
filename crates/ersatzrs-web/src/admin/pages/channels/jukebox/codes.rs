//! Clip-code and reserved-range forms use the edition generation for each edit.
use super::{cooldowns, style, tr, TextKey};
use crate::admin::ui::primitives::button::{btn_class, ButtonVariant};
use leptos::prelude::*;

pub(crate) struct Edition {
    pub generation: String,
    pub cooldowns: cooldowns::Editor,
    pub clips: Vec<(i64, String, String, String)>,
    pub ranges: Vec<(String, u16, u16)>,
}

pub(super) fn identity(id: i64, generation: String) -> impl IntoView {
    view! {
        <input type="hidden" name="collection_id" value=id.to_string()/>
        <input type="hidden" name="generation" value=generation/>
    }
}

fn number(name: &'static str, label: TextKey, value: String, locked: bool) -> impl IntoView {
    view! {<label class=style::field><span class=style::label>{tr(label)}</span>
        <input class=style::input type="number" list=(name=="start").then_some("jukebox-range-starts") name=name min="1" max="999" step="1" inputmode="numeric" value=value readonly=locked required/>
    </label>}
}

fn reservation(id: i64, generation: &str, range: Option<(String, u16, u16)>) -> impl IntoView {
    let fixed = range.is_some();
    let (name, first, last) = range.unwrap_or_default();
    view! {
        <form method="post" action="/admin-api/collections/jukebox/island/save">
        {identity(id,generation.to_owned())}
        <label class=style::field><span class=style::label>{tr(TextKey::Name)}</span>
            <input class=style::input name="name" value=name maxlength="80" required/>
        </label>
        {number("first",TextKey::JukeboxFirst,if fixed{first.to_string()}else{String::new()},fixed)}
        {number("last",TextKey::JukeboxLast,if fixed{last.to_string()}else{String::new()},false)}
        <button class=btn_class(ButtonVariant::Primary) type="submit">{tr(TextKey::Save)}</button>
        {fixed.then(||view!{ " "<button class=btn_class(ButtonVariant::Danger) type="submit" formnovalidate formaction="/admin-api/collections/jukebox/island/delete">{tr(TextKey::Delete)}</button>})}
        </form>
    }
}

pub(super) fn editor(
    id: i64,
    edition: Edition,
    edit: Option<i64>,
    all: bool,
    cooldown_result: &str,
    focus: u16,
) -> AnyView {
    let generation = edition.generation;
    let rows = edition
        .clips
        .iter()
        .filter_map(|(media, code, title, artist)| {
            let (interval, custom) = edition.cooldowns.interval(*media);
            Some(super::draft::Clip {
                key: code.parse().ok()?,
                media: *media,
                title: title.clone(),
                artist: artist.clone(),
                interval,
                custom,
            })
        })
        .collect::<Vec<_>>();
    let ranges = edition.ranges.clone();
    let default_interval = edition.cooldowns.default_interval();
    let range_starts = edition
        .ranges
        .iter()
        .map(|(name, first, last)| {
            let label = format!("{name} · {first:03}–{last:03}");
            view! {<option value=first.to_string() label=label/>}
        })
        .collect_view();
    let selected = edition.clips.iter().find(|c| Some(c.0) == edit);
    let select_url = format!("/collections/jukebox?collection_id={id}&select=all#clip-codes");
    let clear_url = format!("/collections/jukebox?collection_id={id}#clip-codes");
    view!{
        <datalist id="jukebox-range-starts">{range_starts}</datalist>
        <section id="clip-codes" class="jb-clips">
        <details id="code-ranges"><summary>{tr(TextKey::JukeboxDeskRanges)}</summary>
            <p>{tr(TextKey::JukeboxIslandHint)}</p>
            {edition.ranges.into_iter().map(|r|{
                let summary=format!("{:03}–{:03} · {}",r.1,r.2,r.0);
                view!{<details><summary>{summary}</summary>{reservation(id,&generation,Some(r))}</details>}
            }).collect_view()}
            {reservation(id,&generation,None)}
        </details>
        {selected.map(|(clip,code,title,_)|view!{<form id="edit-clip" method="post" action="/admin-api/collections/jukebox/renumber">
            <h4>{title.clone()}</h4>
            {identity(id,generation.clone())}
            <input type="hidden" name="media_id" value=clip.to_string()/>
            {number("start",TextKey::JukeboxStart,code.clone(),false)}
            <label class=style::checkbox_label><input name="swap" type="checkbox" value="true"/> " "{tr(TextKey::JukeboxSwap)}</label>
            <button class=btn_class(ButtonVariant::Primary) type="submit">{tr(TextKey::Save)}</button>
        </form>})}
        {selected.map(|(clip,_,title,_)|cooldowns::item_form(id, &generation, *clip, title, edition.cooldowns.item(*clip), cooldown_result))}
        {selected.map(|_|view!{<a href=clear_url.clone()>{tr(TextKey::JukeboxDeskClips)}</a>})}
        {if edition.clips.is_empty(){view!{<p>{tr(TextKey::JukeboxNoEligible)}</p>}.into_any()}else{
            view!{
            <super::grid::JukeboxGrid id=id focus=focus generation=generation.clone() clips=rows ranges=ranges interval=default_interval/>
            <details id="jb-paste">
                <summary>{tr(TextKey::JukeboxDeskPaste)}</summary>
                <form method="post" action="/admin-api/collections/jukebox/renumber">
                    {identity(id,generation.clone())}
                    <label for="clip-code-moves">{tr(TextKey::JukeboxRearrangeHelp)}</label>
                    <textarea id="clip-code-moves" class=style::input name="moves" rows="5"
                        required spellcheck="false" placeholder="001 002\n002 003\n003 001"></textarea>
                    <button class=style::btn_primary type="submit">{tr(TextKey::JukeboxRearrange)}</button>
                </form>
            </details>
            <div class="jb-fallback">
            <p>{tr(TextKey::JukeboxBulk)}</p>
            <p><a href=select_url>{tr(TextKey::JukeboxSelectAll)}</a>" · "<a href=clear_url>{tr(TextKey::ClearSelection)}</a></p>
            <form method="post" action="/admin-api/collections/jukebox/renumber">
                {identity(id,generation.clone())}
                <ul>{edition.clips.into_iter().map(|(clip,code,title,artist)|{
                    let edit_url=format!("/collections/jukebox?collection_id={id}&clip={clip}#edit-clip");
                    let cooldown_url=format!("/collections/jukebox?collection_id={id}&clip={clip}#item-cooldown");
                    let cooldown_label=format!("{} · {}", tr(TextKey::JukeboxCooldowns), edition.cooldowns.item(clip).description());
                    let cooldown_name=format!("{cooldown_label} · {title}");
                    let edit_name=format!("{} · {title}",tr(TextKey::Edit));
                    view!{<li><label><input type="checkbox" name="media_id" value=clip.to_string() checked=all/>" "
                        <code>{code}</code>" · "{title.clone()}" "{artist}</label>" "
                        <a href=edit_url aria-label=edit_name>{tr(TextKey::Edit)}</a>" · "<a href=cooldown_url aria-label=cooldown_name>{cooldown_label}</a></li>}
                }).collect_view()}</ul>
                {number("start",TextKey::JukeboxStart,String::new(),false)}
                <button class=style::btn_primary type="submit">{tr(TextKey::JukeboxAssign)}</button>
            </form></div>}.into_any()
        }}
        </section>
        <div class="jb-fallback">
        {cooldowns::collection_form(id, &generation, &edition.cooldowns, if edit.is_none() { cooldown_result } else { "" },false)}
        </div>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::i18n::UiLanguage;

    #[test]
    fn jukebox_numbering_forms_keep_the_edition_and_display_order_without_javascript() {
        let html = Owner::new().with(|| {
            provide_context(UiLanguage::Dutch);
            editor(
                4,
                Edition {
                    generation: "edition-b".to_owned(),
                    cooldowns: cooldowns::Editor::fixture(),
                    clips: vec![
                        (98, "002".into(), "First song".into(), "Band".into()),
                        (12, "012".into(), "Second song".into(), "Band".into()),
                    ],
                    ranges: vec![("Classics".into(), 200, 249)],
                },
                Some(12),
                true,
                "",
                0,
            )
            .to_html()
        });
        let (single, bulk) = html
            .split_once("id=\"edit-clip\"")
            .unwrap()
            .1
            .split_once("</form>")
            .unwrap();
        assert!(single.contains("name=\"media_id\" value=\"12\""));
        assert!(single.contains("name=\"swap\""));
        assert!(!bulk.contains("name=\"swap\""));
        assert!(single.contains("name=\"generation\" value=\"edition-b\""));
        assert!(bulk.contains("name=\"generation\" value=\"edition-b\""));
        assert!(
            bulk.find("value=\"98\" checked").unwrap() < bulk.find("value=\"12\" checked").unwrap()
        );
        assert!(html.contains("200–249 · Classics"));
        assert!(html.contains("Begincode"));
        let moves = bulk
            .split("</form>")
            .find(|form| form.contains("id=\"clip-code-moves\""))
            .unwrap();
        assert!(moves.contains("name=\"moves\""));
        assert!(moves.contains("name=\"generation\" value=\"edition-b\""));
        assert!(moves.contains("Bezette codes herschikken"));
        assert!(html.contains("clip=98#item-cooldown"));
        assert!(html.contains("3 min ("));
        let collection = html
            .split_once("id=\"collection-cooldowns\"")
            .unwrap()
            .1
            .split_once("</form>")
            .unwrap()
            .0;
        assert!(collection.contains("name=\"expected_video_minutes\" value=\"12\""));
        assert!(collection.contains("name=\"expected_artist_minutes\" value=\"\""));
        let item = html
            .split_once("id=\"item-cooldown\"")
            .unwrap()
            .1
            .split_once("</form>")
            .unwrap()
            .0;
        assert!(item.contains("name=\"media_id\" value=\"12\""));
        assert!(item.contains("name=\"expected_video_minutes\" value=\"\""));
        assert!(item.contains("12 min (Collectie)"));
        assert!(!item.contains("artist_minutes"));
    }
}
