//! Reviewed actions on the add-on list. Keep the dialog mounted and the
//! selected package frozen until the user confirms or requests a new review.
use leptos::{html, prelude::*};

use super::{
    addon_icon,
    catalog::{catalog, Entry, Step},
    dependencies_view, disable_addon_package, enable_addon_package, install_addon_package,
    load_addon_overview, localized, permissions_view, setting_editor, status_badge, style,
    supports_media_list_import, AddonDetailFeedback, AddonOverview, AddonSettingKind, InstallOffer,
};
use crate::admin::i18n::{addon_check_error_text, tr, use_i18n, TextKey as T};

stylance::import_crate_style!(css, "src/admin/pages/addons/drawer.module.css");

#[derive(Clone)]
pub(super) struct Request {
    pub entry: Entry,
    pub step: Step,
    pub source: Option<String>,
}

#[derive(Clone)]
enum Command {
    Install(InstallOffer),
    Enable(String, String),
    Disable(String),
    Saved,
    Review,
}

impl Command {
    async fn run(self) -> Result<(bool, AddonOverview), ServerFnError> {
        let changed = !matches!(self, Self::Review);
        match self {
            Self::Install(offer) => {
                install_addon_package(
                    offer.repository_id,
                    offer.addon_id,
                    offer.adopt_source,
                    offer.review_token,
                )
                .await?;
            }
            Self::Enable(id, reviewed_content) => {
                enable_addon_package(id, reviewed_content).await?;
            }
            Self::Disable(id) => disable_addon_package(id).await?,
            Self::Saved | Self::Review => {}
        }
        // Installation is separate from permission activation. Only a fresh
        // installed manifest may be used for the next confirmation.
        Ok((changed, load_addon_overview().await?))
    }
}

#[derive(Clone, Copy)]
struct Drawer {
    request: RwSignal<Option<Request>>,
    current: RwSignal<Option<AddonOverview>>,
    recent: RwSignal<Option<String>>,
    installed_now: RwSignal<bool>,
    error: RwSignal<String>,
    saving: RwSignal<bool>,
    action: Action<Command, Result<(bool, AddonOverview), ServerFnError>>,
}

impl Drawer {
    fn busy(self) -> bool {
        self.saving.get() || self.action.pending().get()
    }

    fn close(self) {
        self.request.set(None);
        self.installed_now.set(false);
        self.error.set(String::new());
    }

    fn finish(self, result: Result<(bool, AddonOverview), ServerFnError>) {
        let Some(previous) = self.request.get_untracked() else {
            return;
        };
        let (changed, overview) = match result {
            Ok(value) => value,
            Err(error) => {
                let keys: Vec<_> = previous
                    .entry
                    .installed
                    .iter()
                    .flat_map(|item| &item.manifest.settings)
                    .filter(|s| s.kind == AddonSettingKind::Executable)
                    .map(|s| s.key.clone())
                    .collect();
                self.error
                    .set(addon_check_error_text(use_i18n(), &error.to_string(), &keys).0);
                return;
            }
        };
        let id = previous.entry.id;
        let entry = catalog(&overview).into_iter().find(|item| item.id == id);
        self.current.set(Some(overview));
        if changed {
            self.recent.set(Some(id));
        }
        let Some(entry) = entry else {
            self.close();
            return;
        };
        let source = previous.source;
        let step = if changed {
            if matches!(previous.step, Step::Enable | Step::Manage) || entry.enabled() {
                self.close();
                return;
            }
            if previous.step == Step::Install {
                self.installed_now.set(true);
            }
            if entry.needs_setup() {
                Step::Setup
            } else if entry.unmet_dependency.is_some() {
                Step::Manage
            } else {
                Step::Enable
            }
        } else {
            entry.action(source.as_deref())
        };
        self.error.set(String::new());
        self.request.set(Some(Request {
            entry,
            step,
            source,
        }));
    }
}

pub(super) fn panel(
    request: RwSignal<Option<Request>>,
    current: RwSignal<Option<AddonOverview>>,
    recent: RwSignal<Option<String>>,
) -> impl IntoView {
    let drawer = Drawer {
        request,
        current,
        recent,
        installed_now: RwSignal::new(false),
        error: RwSignal::new(String::new()),
        saving: RwSignal::new(false),
        action: Action::new(|command: &Command| command.clone().run()),
    };
    Effect::new(move |_| {
        if let Some(result) = drawer.action.value().get() {
            drawer.finish(result);
        }
    });
    let dialog = NodeRef::<html::Dialog>::new();
    let trigger = move || {
        request.with(|value| {
            value
                .as_ref()
                .map(|r| format!("addon-action-{}", r.entry.id))
        })
    };
    bind_dialog(dialog, trigger);
    let cancel = move || {
        if !untrack(|| drawer.busy()) {
            drawer.close();
        }
    };
    view! {
        <dialog node_ref=dialog class=css::drawer data-testid="addon-action-drawer"
            aria-labelledby="addon-action-title"
            on:cancel=move |event: leptos::web_sys::Event| { event.prevent_default(); cancel(); }>
            <header class=css::header>
                <h2 id="addon-action-title" tabindex="-1">{move || request.with(|value| value.as_ref().map(|r| {
                    tr(match r.step {
                        Step::Install => T::AddonInstallTitle,
                        Step::Update => T::AddonUpdateTitle,
                        Step::Enable if drawer.installed_now.get() => T::AddonInstallComplete,
                        Step::Enable => T::AddonEnableTitle,
                        Step::Setup => T::AddonSetupTitle,
                        Step::Manage => T::AddonManageTitle,
                    })
                }))}</h2>
                <button type="button" class=css::close aria-label=tr(T::Close)
                    disabled=move || drawer.busy() on:click=move |_| cancel()>"×"</button>
            </header>
            {move || request.with(|value| value.as_ref().map(|r| contents(drawer, r)))}
        </dialog>
    }
}

pub(super) fn sources_panel(
    open: RwSignal<bool>,
    current: RwSignal<Option<AddonOverview>>,
) -> impl IntoView {
    let dialog = NodeRef::<html::Dialog>::new();
    bind_dialog(dialog, move || {
        open.get().then(|| "addon-sources-trigger".to_owned())
    });
    view! {
        <dialog node_ref=dialog class=css::drawer data-testid="addon-sources-drawer"
            aria-labelledby="addon-sources-title"
            on:cancel=move |event: leptos::web_sys::Event| { event.prevent_default(); open.set(false); }>
            <header class=css::header>
                <h2 id="addon-sources-title" tabindex="-1">{tr(T::ManageAddonSources)}</h2>
                <button type="button" class=css::close aria-label=tr(T::Close)
                    on:click=move |_| open.set(false)>"×"</button>
            </header>
            <div class=css::body>
                {move || if open.get() {
                    current.get_untracked().map(super::sources::panels)
                } else {
                    None
                }}
            </div>
            <footer class=css::footer>
                <button type="button" class=style::btn_secondary on:click=move |_| open.set(false)>{tr(T::Close)}</button>
            </footer>
        </dialog>
    }
}

// Native dialogs contain focus and restore it automatically unless a filter
// or a server refresh replaced the opener. Fall back to the row or search.
fn bind_dialog(dialog: NodeRef<html::Dialog>, trigger: impl Fn() -> Option<String> + 'static) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let previous = StoredValue::new(None::<String>);
        Effect::new(move |_| {
            let Some(panel) = dialog.get() else { return };
            if let Some(id) = trigger() {
                previous.set_value(Some(id));
                if !panel.open() {
                    let _ = panel.show_modal();
                }
                if let Ok(Some(title)) = panel.query_selector("h2") {
                    let _ = title.unchecked_into::<web_sys::HtmlElement>().focus();
                }
            } else if panel.open() {
                panel.close();
                if let Some(document) = panel.owner_document() {
                    if document.active_element() == document.body().map(Into::into) {
                        let target = previous
                            .get_value()
                            .and_then(|id| document.get_element_by_id(&id))
                            .or_else(|| document.get_element_by_id("addon-search"));
                        if let Some(target) =
                            target.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                        {
                            let _ = target.focus();
                        }
                    }
                }
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (dialog, trigger);
}

fn contents(drawer: Drawer, request: &Request) -> impl IntoView + use<> {
    let entry = &request.entry;
    let step = request.step;
    let offer = entry.offer(request.source.as_deref());
    let reviewing = matches!(step, Step::Install | Step::Update);
    let installed = entry.installed.as_ref();
    let offer_review = offer.filter(|_| reviewing || installed.is_none());
    let selected_id = offer_review
        .map(|o| o.repository_id.as_str())
        .or_else(|| installed.and_then(|i| i.repository_id.as_deref()));
    let (source, trust, allow_unknown) = drawer.current.with_untracked(|current| {
        let repository = current.as_ref().and_then(|data| {
            data.repositories
                .iter()
                .find(|r| Some(r.id.as_str()) == selected_id)
        });
        let source = repository.map_or_else(
            || {
                selected_id
                    .unwrap_or_else(|| tr(T::AddonLocalFile))
                    .to_owned()
            },
            |r| format!("{} · {}", r.name, r.id),
        );
        let trust = match (offer_review, installed) {
            (None, Some(i)) => i.trust_tier.clone(),
            _ => repository.map_or_else(|| "unverified".to_owned(), |r| r.kind.clone()),
        };
        (
            source,
            trust,
            current
                .as_ref()
                .is_some_and(|o| o.unverified_sources_enabled),
        )
    });
    let unknown = reviewing && trust != "official";
    let blocked = unknown && !allow_unknown;
    let (name, summary, icon, version, rights, dependencies) = if let Some(o) = offer_review {
        let offer = &o.addon;
        let version = installed.map_or_else(
            || offer.version.to_string(),
            |i| format!("{} → {}", i.version, offer.version),
        );
        (
            localized(&offer.name),
            localized(&offer.summary),
            o.icon_url.clone(),
            version,
            permissions_view(&offer.capabilities, &offer.permissions),
            dependencies_view(&offer.dependencies),
        )
    } else if let Some(i) = installed {
        let capabilities = i
            .manifest
            .capabilities
            .iter()
            .map(|c| c.id.clone())
            .collect::<Vec<_>>();
        (
            entry.name.clone(),
            entry.summary.clone(),
            i.icon_url.clone(),
            i.version.clone(),
            permissions_view(&capabilities, &i.manifest.permissions),
            dependencies_view(&i.manifest.dependencies),
        )
    } else {
        return view! { <p role="alert">{tr(T::AddonNotFound)}</p> }.into_any();
    };
    let status = if let Some(i) = installed {
        if i.enabled {
            T::Enabled
        } else {
            T::Disabled
        }
    } else if offer.is_some_and(|o| !o.host_compatible) {
        T::Incompatible
    } else if !offer.is_some_and(|o| o.package_available && o.review_token.is_some()) {
        T::PackageUnavailable
    } else {
        T::Available
    };
    let mut href = format!("/settings/addons/{}", entry.id);
    if let Some(offer) = offer {
        href.push_str("?source=");
        href.push_str(&urlencoding::encode(&offer.repository_id));
    }
    let import = step == Step::Manage
        && installed.is_some_and(|i| {
            i.enabled
                && supports_media_list_import(
                    &i.manifest
                        .capabilities
                        .iter()
                        .map(|c| c.id.clone())
                        .collect::<Vec<_>>(),
                )
        });
    let submitted = drawer.installed_now.get_untracked();
    let close_label = if submitted {
        T::AddonLater
    } else if step == Step::Manage {
        T::Close
    } else {
        T::Cancel
    };
    let setup = step == Step::Setup;
    let editor = if setup {
        required_field(drawer, entry)
    } else {
        None
    };
    let help = match step {
        Step::Install => Some(T::InstallLeavesDisabled),
        Step::Update => Some(T::AddonUpdateHelp),
        Step::Enable => Some(T::AddonEnableHelp),
        Step::Setup => Some(T::AddonSetupHelp),
        Step::Manage => None,
    };
    let command = match step {
        Step::Install | Step::Update if !blocked => offer.and_then(|o| {
            Some(Command::Install(InstallOffer {
                repository_id: o.repository_id.clone(),
                addon_id: entry.id.clone(),
                // Adopting a source must remain an explicit decision on the
                // detail page, never a side effect of a catalog filter.
                adopt_source: false,
                review_token: o.review_token.clone()?,
            }))
        }),
        Step::Enable => {
            installed.map(|i| Command::Enable(entry.id.clone(), i.content_sha256.clone()))
        }
        Step::Manage if entry.enabled() => Some(Command::Disable(entry.id.clone())),
        _ => None,
    };
    let confirm_label = match step {
        Step::Install => T::Install,
        Step::Update => T::UpdateAddon,
        Step::Enable => T::Enable,
        Step::Manage => T::Disable,
        Step::Setup => T::Save,
    };
    let command_absent = command.is_none();
    let failed = move || drawer.error.with(|s| !s.is_empty());
    let dependency = entry.unmet_dependency.clone();
    let dependencies_met = dependency.is_none();
    let package_id = entry.id.clone();
    view! {
        <div class=css::body aria-busy=move || drawer.busy().to_string()>
            <div class=css::identity>
                {addon_icon(icon, &name)}
                <div><h3>{name}</h3><p>{summary}</p></div>
            </div>
            <p class=css::success hidden=!submitted>{tr(T::FilePackageInstalled)}</p>
            <p class=css::warning hidden=!setup>{tr(T::AddonSetupHelp)}</p>
            {editor}
            <dl class=css::facts>
                <div><dt>{tr(T::Source)}</dt><dd>{source}" "{status_badge(&trust)}</dd></div>
                <div><dt>{tr(T::Version)}</dt><dd><code>{version}</code></dd></div>
                <div><dt>{tr(T::Status)}</dt><dd>{tr(status)}</dd></div>
            </dl>
            <p hidden=!unknown class=css::warning>{tr(T::ThirdPartyRepositoryWarning)}</p>
            <p hidden=!blocked class=css::warning>{tr(T::UnknownSourcesRequired)}" "
                <a href="/settings/addons?view=sources">{tr(T::ManageAddonSources)}</a>
            </p>
            <p hidden=dependencies_met class=css::warning>
                {tr(T::Dependencies)}" · "{dependency}
            </p>
            {dependencies}
            {rights}
            <p hidden=step!=Step::Enable>{tr(T::EnableActivatesPermissions)}</p>
            <p class=css::note hidden=setup || help.is_none()>{help.map(tr)}</p>
            <div class=css::links>
                <a href=href>{tr(T::Details)}</a>
                <a hidden=!import href=format!("/media/addon-lists/add?addon_id={package_id}")>{tr(T::ImportAList)}</a>
            </div>
        </div>
        <div class=css::failure role="alert" hidden=move || !failed()>{move || drawer.error.get()}</div>
        <footer class=css::footer>
            <button type="button" class=style::btn_secondary disabled=move || drawer.busy()
                on:click=move |_| drawer.close()>{tr(close_label)}</button>
            <button type="button" data-testid="addon-action-confirm"
                class=if step == Step::Manage { style::btn_secondary } else { style::btn_primary }
                hidden=move || command_absent && !failed()
                disabled=move || drawer.busy()
                on:click=move |_| {
                    let op = if untrack(failed) { Some(Command::Review) } else { command.clone() };
                    if let Some(op) = op {
                        drawer.action.dispatch(op);
                    }
                }>{move || if drawer.action.pending().get() {
                    tr(T::Loading)
                } else if failed() {
                    tr(T::AddonReviewAgain)
                } else {
                    tr(confirm_label)
                }}</button>
        </footer>
    }.into_any()
}

// Guide one missing field at a time. A successful save reloads the manifest
// without throwing away unsaved edits from any sibling configuration fields.
fn required_field(drawer: Drawer, entry: &Entry) -> Option<AnyView> {
    let field = entry.missing_setting()?;
    let installed = entry.installed.as_ref()?;
    let stored = installed
        .settings
        .iter()
        .find(|row| row.key == field.key)
        .cloned();
    let feedback = AddonDetailFeedback {
        enabled: RwSignal::new(installed.enabled),
        unavailable_tool: RwSignal::new(None),
        saving: drawer.saving,
        status: RwSignal::new(String::new()),
        checked_at: RwSignal::new(String::new()),
    };
    Some(setting_editor(
        entry.id.clone(),
        false,
        field.clone(),
        stored,
        feedback,
        Signal::derive(move || {
            drawer.action.pending().get() || drawer.error.with(|e| !e.is_empty())
        }),
        Some(Callback::new(move |()| {
            drawer.action.dispatch(Command::Saved);
        })),
    ))
}
