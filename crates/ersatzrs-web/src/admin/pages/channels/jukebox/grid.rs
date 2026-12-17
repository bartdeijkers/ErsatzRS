//! Hydrated part of the editor. The edition, toolbar and all mutations remain
//! ordinary server-rendered forms when the bundle is unavailable.
use super::{
    codes::identity,
    draft::{Clip, Code, Draft, Keys, Mode, Plan},
    tr, TextKey as T,
};
use leptos::prelude::*;

#[derive(Clone, Copy)]
struct Grid {
    state: RwSignal<Draft>,
    free: Memo<Keys>,
    preview: RwSignal<String>,
    group: RwSignal<Keys>,
    mode: RwSignal<Mode>,
    start: RwSignal<String>,
    panel: NodeRef<leptos::html::Dialog>,
    alert: RwSignal<String>,
}
impl Grid {
    fn adjacent(self, key: Code, up: bool) -> Option<Code> {
        let n = self.state.with(|s| s.codes[&key]);
        self.free.with(|free| {
            if up {
                free.range(n + 1..).next().copied()
            } else {
                free.range(..n).next_back().copied()
            }
        })
    }
    fn open(self, group: Keys, mode: Mode, start: String) {
        if group.is_empty() {
            return;
        }
        self.group.set(group);
        self.mode.set(mode);
        self.start.set(start);
        if let Some(dialog) = self.panel.get_untracked() {
            let _ = dialog.show_modal();
        }
    }
    fn plan(self) -> Plan {
        let start = self.start.get().parse().unwrap_or_default();
        self.state
            .with(|s| s.destination(&self.group.get(), start, self.mode.get()))
    }
    fn commit(self) {
        let plan = self.plan();
        let Some(focus) = self.state.with_untracked(|s| {
            s.sorted()
                .into_iter()
                .find(|k| self.group.with_untracked(|g| g.contains(k)))
        }) else {
            return;
        };
        if plan.is_empty() {
            return;
        }
        if let Some(dialog) = self.panel.get_untracked() {
            dialog.close();
        }
        self.alert.set(String::new());
        self.state.update(|s| {
            s.filter.clear();
            s.custom = false;
            s.range = None;
            s.apply(plan, focus);
        });
        reveal(focus);
    }
    fn nudge(self, key: Code, down: bool) {
        self.state.update(|s| {
            let p = s.nudge(&s.group(key), down);
            s.apply(p, key);
        });
        reveal(key);
    }
    fn assign(self, key: Code, value: &str) {
        let Ok(n) = value.parse::<Code>() else {
            self.alert.set(tr(T::JukeboxPageInvalidCode).into());
            return;
        };
        if !(1..=999).contains(&n) {
            self.alert.set(tr(T::JukeboxPageInvalidCode).into());
            return;
        }
        self.alert.set(String::new());
        if self.state.with_untracked(|s| s.codes[&key] == n) {
            return;
        }
        if self
            .state
            .with_untracked(|s| s.codes.values().any(|v| *v == n))
        {
            self.open(Keys::from([key]), Mode::Swap, format!("{n:03}"));
        } else {
            self.state.update(|s| s.apply(Plan::from([(key, n)]), key));
            reveal(key);
        }
    }

    // The pointer adapter owns geometry and capture only. It reports row keys,
    // never new code assignments. Filtered ordering is resolved here.
    fn pointer(self, command: &str) {
        let mut args = command.split_whitespace();
        let Some(kind) = args.next() else { return };
        if kind == "page" {
            self.state.update(|s| {
                s.page = if args.next() == Some("prev") {
                    s.page.saturating_sub(1)
                } else {
                    (s.page + 1).min(s.filtered().len().saturating_sub(1) / s.size)
                }
            });
            return;
        }
        let (Some(key), Some(anchor)) = (
            args.next().and_then(|v| v.parse::<Code>().ok()),
            args.next().and_then(|v| v.parse::<Code>().ok()),
        ) else {
            return;
        };
        let after = args.next() == Some("after");
        let plan = self
            .state
            .with_untracked(|s| s.drag(&s.group(key), anchor, after));
        if kind == "drop" && !plan.is_empty() {
            self.state.update(|s| s.apply(plan, key));
            reveal(key);
        } else {
            self.alert.set(String::new());
            self.preview.set(self.state.with_untracked(|s| {
                if plan.is_empty() {
                    return String::new();
                }
                let keys = s.group(key);
                let mut codes = keys
                    .iter()
                    .map(|k| plan.get(k).copied().unwrap_or(s.codes[k]))
                    .collect::<Vec<_>>();
                codes.sort_unstable();
                if codes.len() == 1 {
                    format!("{:03}", codes[0])
                } else {
                    format!(
                        "{} → {:03}–{:03}",
                        codes.len(),
                        codes[0],
                        codes[codes.len() - 1]
                    )
                }
            }));
        }
    }
}

fn reveal(key: Code) {
    #[cfg(target_arch = "wasm32")]
    request_animation_frame(move || {
        if let Ok(Some(row)) = document().query_selector(&format!("[data-jb-key='{key}']")) {
            row.scroll_into_view();
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = key;
}

#[island]
#[allow(
    clippy::too_many_lines,
    reason = "The island lays out the controls, table and save bar in document order"
)]
pub fn JukeboxGrid(
    id: i64,
    focus: Code,
    generation: String,
    clips: Vec<Clip>,
    ranges: Vec<(String, Code, Code)>,
    interval: String,
) -> impl IntoView {
    let mut draft = Draft::new(clips);
    if draft.clips.contains_key(&focus) {
        draft.reveal(focus);
    }
    let state = RwSignal::new(draft);
    let grid = Grid {
        state,
        free: Memo::new(move |_| state.with(Draft::free_codes)),
        preview: RwSignal::new(String::new()),
        group: RwSignal::new(Keys::new()),
        mode: RwSignal::new(Mode::Insert),
        start: RwSignal::new(String::new()),
        panel: NodeRef::new(),
        alert: RwSignal::new(String::new()),
    };
    let ready = RwSignal::new(false);
    Effect::new(move |_| ready.set(true));
    let dirty = move || state.with(|s| !s.history.is_empty());
    let keys = Memo::new(move |_| {
        if ready.get() {
            state.with(Draft::page_keys)
        } else {
            Vec::new()
        }
    });
    let total = Memo::new(move |_| state.with(|s| s.filtered().len()));
    let selected = move || state.with(|s| s.selected.len());
    let subset = move || state.with(|s| !s.pinned.is_empty());
    let outside = move || {
        state.with(|s| {
            s.selected.len() - keys.with(|v| v.iter().filter(|k| s.selected.contains(k)).count())
        })
    };
    let target = move || {
        grid.open(
            state.with_untracked(|s| s.selected.clone()),
            Mode::Insert,
            String::new(),
        );
    };
    let no_ranges = ranges.is_empty();
    let range_options = ranges
        .into_iter()
        .map(|(name, a, b)| {
            let value = format!("{a}-{b}");
            let label = format!("{a:03}–{b:03} · {name}");
            view! {<option value=value>{label}</option>}
        })
        .collect_view();
    view! {
        <div class="jb-grid" data-ready=move ||ready.get().to_string() data-dirty=move ||dirty().to_string()>
            <div class="jb-tools" hidden=subset>
                <input type="search" aria-label=tr(T::JukeboxDeskFind) placeholder=tr(T::JukeboxDeskFind)
                    prop:value=move ||state.with(|s|s.filter.clone())
                    on:input=move |e|state.update(|s|{s.filter=event_target_value(&e).to_lowercase();s.refilter()})/>
                <label><input type="checkbox" prop:checked=move ||state.with(|s|s.custom)
                    on:change=move |e|state.update(|s|{s.custom=event_target_checked(&e);s.refilter()})/>{tr(T::JukeboxDeskOwn)}</label>
                <select hidden=no_ranges aria-label=tr(T::JukeboxDeskRanges)
                    prop:value=move ||state.with(|s|s.range.map_or_else(String::new,|(a,b)|format!("{a}-{b}")))
                    on:change=move |e|state.update(|s|{
                        s.range=event_target_value(&e).split_once('-').and_then(|(a,b)|Some((a.parse().ok()?,b.parse().ok()?)));
                        s.refilter();
                    })>
                    <option value="">{tr(T::All)}</option>{range_options}
                </select>
            </div>
            <div class="jb-tools" hidden=move ||!subset()>
                <button on:click=move |_|state.update(Draft::toggle_subset)>"‹ "{tr(T::JukeboxDeskClips)}</button>
                <span>{tr(T::JukeboxRearrange)}" · "{move ||total.get()}</span>
            </div>
            <div class="jb-selection">
                <small hidden=move ||selected()!=0>{tr(T::JukeboxDeskHint)}</small>
                <span role="status" hidden=move ||selected()==0>{tr(T::JukeboxDeskSelected)}" · "{selected}
                    <small hidden=move ||outside()==0>" · "{tr(T::JukeboxDeskOtherPage)}" "{outside}</small>
                </span>
                <button hidden=move ||selected()==0||subset() on:click=move |_|target()>{tr(T::JukeboxDeskMove)}</button>
                <button class="jb-link" hidden=move ||selected()==0 on:click=move |_|state.update(|s|s.selected.clear())>{tr(T::ClearSelection)}</button>
                <details class="jb-menu">
                    <summary>{tr(T::Actions)}</summary>
                    <div>
                        <button on:click=move |_|state.update(|s|{
                            let keys=s.page_keys();let all=keys.iter().all(|k|s.selected.contains(k));
                            for k in keys{if all{s.selected.remove(&k);}else{s.selected.insert(k);}}
                        })>{tr(T::JukeboxDeskPage)}</button>
                        <button on:click=move |_|state.update(|s|s.selected=s.filtered().into_iter().collect())>{tr(T::SelectAll)}" ("{move ||total.get()}")"</button>
                        <button hidden=subset disabled=move ||selected()<2 on:click=move |_|state.update(Draft::toggle_subset)>{tr(T::JukeboxRearrange)}</button>
                        <button hidden=subset disabled=move ||selected()==0 on:click=move |_|grid.open(state.with_untracked(|s|s.selected.clone()),Mode::Assign,String::new())>{tr(T::JukeboxAssign)}</button>
                    </div>
                </details>
            </div>
            <input type="hidden" data-jb-command="" on:input=move |e|grid.pointer(&event_target_value(&e))/>
            <div hidden class="jb-line"></div>
            <div hidden class="jb-ghost">{move ||grid.preview.get()}</div>
            <table>
                <thead><tr><th aria-label=tr(T::JukeboxDeskMove)></th><th aria-sort="ascending">{tr(T::JukeboxDeskCode)}</th>
                <th>{tr(T::Artist)}</th><th>{tr(T::Title)}</th><th>{tr(T::JukeboxCooldowns)}<small>{interval}</small></th><th aria-label=tr(T::Actions)></th></tr></thead>
                <tbody>
                    <For each=move ||keys.get() key=|key|*key children=move |key|clip_row(grid,id,key)/>
                </tbody>
            </table>
            <p hidden=move ||total.get()!=0>{tr(T::NoItems)}</p>
            <div class="jb-pager">
                <label>{tr(T::RowsPerPage)}
                    <select on:change=move |e|state.update(|s|{s.size=event_target_value(&e).parse().unwrap_or(10);s.page=0})>
                       <option>"10"</option><option>"25"</option><option>"50"</option><option>"100"</option><option value="999">{tr(T::All)}</option>
                    </select>
                </label>
                <span>{move ||state.with(|s|format!("{}–{} / {}",s.page*s.size+usize::from(total.get()!=0),s.page*s.size+keys.with(Vec::len),total.get()))}</span>
                <button data-jb-prev="" disabled=move ||state.with(|s|s.page==0) on:click=move |_|grid.pointer("page prev")>"‹ "{tr(T::PreviousPage)}</button>
                <button data-jb-next="" disabled=move ||state.with(|s|(s.page+1)*s.size>=total.get()) on:click=move |_|grid.pointer("page next")>{tr(T::NextPage)}" ›"</button>
            </div>
            <div class="jb-footer" hidden=move ||!dirty()&&grid.alert.get().is_empty()>
                <span role="alert">{move ||grid.alert.get()}</span>
                <form hidden=move ||!dirty() method="post" action="/admin-api/collections/jukebox/renumber">
                    {identity(id,generation)}
                    <input type="hidden" name="draft" prop:value=move ||state.with(Draft::payload)/>
                    <input type="hidden" name="focus" prop:value=move ||state.with(|s|s.focus.map_or_else(String::new,|k|s.codes[&k].to_string()))/>
                    <div role="status">{tr(T::JukeboxDeskChanges)}" · "{move ||state.with(|s|s.changes().len())}<small>{tr(T::UnsavedChanges)}</small></div>
                    <button type="button" on:click=move |_|state.update(Draft::undo)>{tr(T::Undo)}</button>
                    <button type="button" class="jb-link" on:click=move |_|state.update(Draft::discard)>{tr(T::Cancel)}</button>
                    <button type="submit" class="jb-primary">{tr(T::JukeboxDeskSave)}</button>
                </form>
            </div>
            {destination(grid)}
        </div>
    }
}
fn clip_row(grid: Grid, id: i64, key: Code) -> impl IntoView {
    let s = grid.state;
    let clip = s.with_untracked(|d| d.clips[&key].clone());
    let name = format!("{} — {}", clip.artist, clip.title);
    let code = move || s.with(|d| format!("{:03}", d.codes[&key]));
    let selected = move || s.with(|d| d.selected.contains(&key));
    let subset = move || s.with(|d| !d.pinned.is_empty());
    let step = move |up| {
        let next = move || grid.adjacent(key, up);
        let label = tr(if up {
            T::JukeboxDeskNextFree
        } else {
            T::JukeboxDeskPrevFree
        });
        view! {<button disabled=move ||next().is_none() aria-label=label title=move ||next().map(|n|format!("{label} · {n:03}"))
        on:click=move |_|{if let Some(n)=next(){grid.assign(key,&n.to_string())}}>{if up{"▲"}else{"▼"}}</button>}
    };
    let edit = format!(
        "/collections/jukebox?collection_id={id}&clip={}#edit-clip",
        clip.media
    );
    let cooldown = format!(
        "/collections/jukebox?collection_id={id}&clip={}#item-cooldown",
        clip.media
    );
    let open = move || {
        grid.open(
            s.with_untracked(|d| d.group(key)),
            Mode::Insert,
            String::new(),
        );
    };
    view! {
        <tr data-jb-key=key.to_string() aria-selected=move ||selected().to_string()>
            <td><button class="jb-handle" aria-label=format!("{} {name}",tr(T::JukeboxDeskMove))
                on:click=move |_|{if !subset(){open()}}
                on:keydown=move |e|{match e.key().as_str(){
                    "ArrowUp"=>{e.prevent_default();grid.nudge(key,false)},
                    "ArrowDown"=>{e.prevent_default();grid.nudge(key,true)},
                    _=>{}
                }}>"⠿"</button></td>
            <td>
                <code hidden=move ||!subset()>{code}</code>
                <div class="jb-number" hidden=subset>
                <input inputmode="numeric" maxlength="3" aria-label=format!("{} · {name}",tr(T::JukeboxDeskCode))
                    value=code prop:value=code on:focus=move |e|{event_target::<leptos::web_sys::HtmlInputElement>(&e).select()}
                    on:keydown=move |e|{
                        let input=event_target::<leptos::web_sys::HtmlInputElement>(&e);
                        match e.key().as_str(){
                            "Enter"=>{e.prevent_default();let _=input.blur();},
                            "Escape"=>input.set_value(&code()),
                            "ArrowUp"|"ArrowDown"=>{e.prevent_default();if let Some(n)=grid.adjacent(key,e.key()=="ArrowUp"){grid.assign(key,&n.to_string());}},
                            _=>{}
                        }
                    }
                    on:change=move |e|{
                        let input=event_target::<leptos::web_sys::HtmlInputElement>(&e);
                        grid.assign(key,&input.value());input.set_value(&code());
                    }/>
                    <div>{step(true)}{step(false)}</div>
                </div>
                <small hidden=move ||s.with(|d|d.codes[&key]==key)>{format!("{key:03} → ")}{code}</small>
            </td>
            <td>{clip.artist.clone()}</td>
            <td><button class="jb-pick" aria-pressed=move ||selected().to_string()
                on:click=move |_|s.update(|d|{if !d.selected.remove(&key){d.selected.insert(key);}})>
                <span>{clip.title}<small>{clip.artist}</small></span><span aria-hidden="true" hidden=move ||!selected()>"✓"</span></button></td>
            <td><a href=cooldown data-custom=clip.custom.to_string()>{clip.interval}</a></td>
            <td><a href=edit aria-label=format!("{} · {name}",tr(T::Edit))>{tr(T::Edit)}</a></td>
        </tr>
    }
}

fn destination(grid: Grid) -> impl IntoView {
    let mode = grid.mode;
    let plan = Memo::new(move |_| grid.plan());
    let selection = move || grid.group.with(Keys::len);
    let rows = move || {
        grid.state.with(|s| {
            let members = grid.group.get();
            let changes = plan.get();
            let mut rows = Vec::new();
            for k in s.sorted() {
                if let Some(&to) = changes.get(&k) {
                    let clip = &s.clips[&k];
                    rows.push((
                        !members.contains(&k),
                        to,
                        s.codes[&k],
                        format!("{} — {}", clip.artist, clip.title),
                    ));
                }
            }
            rows.sort();
            rows
        })
    };
    let missing = move || plan.with(Plan::is_empty);
    view! {
        <dialog node_ref=grid.panel aria-labelledby="jb-dialog-title">
            <h2 id="jb-dialog-title">{tr(T::JukeboxDeskMove)}" · "{selection}</h2>
            <div class="jb-modes" hidden=move ||mode.get()==Mode::Assign>
                <label><input type="radio" name="jb-mode" prop:checked=move ||mode.get()==Mode::Insert on:change=move |_|mode.set(Mode::Insert)/>{tr(T::JukeboxDeskInsert)}</label>
                <label><input type="radio" name="jb-mode" prop:checked=move ||mode.get()==Mode::Swap on:change=move |_|mode.set(Mode::Swap)/>{tr(T::JukeboxDeskExchange)}</label>
            </div>
            <label>{tr(T::JukeboxStart)}
                <input inputmode="numeric" maxlength="3" autofocus placeholder="015"
                    prop:value=move ||grid.start.get() on:input=move |e|grid.start.set(event_target_value(&e))
                    on:keydown=move |e|{if e.key()=="Enter"{e.prevent_default();grid.commit()}}/>
            </label>
            <p hidden=move ||mode.get()!=Mode::Swap>{tr(T::JukeboxDeskExchangeHint)}</p>
            <p role="alert" hidden=move ||!missing()||grid.start.get().is_empty()>{move ||tr(if mode.get()==Mode::Assign{T::JukeboxOccupied}else{T::JukeboxInvalid})}</p>
            <div class="jb-preview" tabindex="0" hidden=missing>
                <For each=rows key=|r|r.clone() children=move |(other,to,from,title)|view!{
                    <div data-other=other.to_string()><code>{format!("{from:03} → {to:03}")}</code><span>{title}</span></div>
                }/>
            </div>
            <p role="status" hidden=missing>{tr(T::JukeboxDeskChanges)}" · "{move ||plan.with(Plan::len)}</p>
            <div class="jb-dialog-actions">
                <button class="jb-link" on:click=move |_|{if let Some(panel)=grid.panel.get_untracked(){panel.close()}}>{tr(T::Cancel)}</button>
                <button class="jb-primary" disabled=missing on:click=move |_|grid.commit()>{move ||tr(match mode.get(){Mode::Swap=>T::JukeboxDeskExchange,Mode::Insert=>T::JukeboxDeskInsert,Mode::Assign=>T::JukeboxAssign})}</button>
            </div>
        </dialog>
    }
}
