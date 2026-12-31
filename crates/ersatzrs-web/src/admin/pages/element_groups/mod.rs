//! Manage reusable teletext and graphics groups. The server owns link resolution,
//! publication state and export contents. A review is read-only until confirmed.
mod drawer;
mod editor;
mod overview;
mod review;

use leptos::prelude::*;

use crate::admin::i18n::{element_group_count as count, provide_i18n_context, tr, TextKey as T};
use crate::admin::server_fns::element_groups::{
    delete_unlinked_element_group, load_element_groups, prepare_element_group_export,
    review_element_group, save_element_group, GroupCatalog, GroupDraft, GroupReview,
};
use crate::admin::ui::primitives::{
    help_disclosure::HelpDisclosure,
    icon::{Icon, IconName},
    resource_state::admin_result_view,
    table::list_style,
};

stylance::import_crate_style!(style, "src/admin/pages/element_groups/groups.module.css");

/// Server-rendered library with an interactive selection and review panel.
#[component]
pub fn ElementGroupsPage() -> impl IntoView {
    // Resolve the initial list on the server before creating the island.
    // The client must see the same rows when it attaches the handlers.
    let content = Suspend::new(async move {
        admin_result_view(
            load_element_groups().await.map_err(error_message),
            |catalog| view! { <ElementGroupsManager catalog/> }.into_any(),
        )
    });
    view! {
        <div class=list_style::overview data-stitch-surface data-element-groups>
            {content}
            <HelpDisclosure title=tr(T::ElementGroupHelp)>
                <p>{tr(T::ElementGroupHelpBody)}</p>
            </HelpDisclosure>
        </div>
    }
}

#[island]
fn ElementGroupsManager(catalog: GroupCatalog) -> impl IntoView {
    provide_i18n_context();
    let state = State::new(catalog);
    view! {
        <div class=style::page data-asset-list>
            {overview::library(state)}
            {drawer::panel(state)}
        </div>
    }
}

fn error_message(error: ServerFnError) -> String {
    match error {
        ServerFnError::ServerError(message) => message,
        _ => tr(T::ElementGroupUnavailable).to_owned(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Closed,
    Edit,
    Link,
    Review,
    Export,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    Idle,
    Reviewing,
    Saving,
}

#[derive(Clone, Copy)]
struct State {
    catalog: RwSignal<GroupCatalog>,
    original: RwSignal<GroupDraft>,
    draft: RwSignal<GroupDraft>,
    step: RwSignal<Step>,
    origin: StoredValue<Step>,
    work: RwSignal<Work>,
    request: StoredValue<u64>,
    download: RwSignal<Option<String>>,
    review: RwSignal<GroupReview>,
    error: RwSignal<String>,
    receipt: RwSignal<Option<(i64, GroupReview)>>,
}

impl State {
    fn new(catalog: GroupCatalog) -> Self {
        let catalog = display_catalog(catalog);
        Self {
            catalog: RwSignal::new(catalog),
            original: RwSignal::new(GroupDraft::default()),
            draft: RwSignal::new(GroupDraft::default()),
            step: RwSignal::new(Step::Closed),
            origin: StoredValue::new(Step::Closed),
            work: RwSignal::new(Work::Idle),
            request: StoredValue::new(0),
            download: RwSignal::new(None),
            review: RwSignal::new(GroupReview::default()),
            error: RwSignal::new(String::new()),
            receipt: RwSignal::new(None),
        }
    }

    fn open(self, id: i64, step: Step) {
        let mut group = if id == 0 {
            GroupDraft::default()
        } else {
            let Some(group) = self
                .catalog
                .with_untracked(|c| c.groups.iter().find(|g| g.id == id).cloned())
            else {
                return;
            };
            group
        };
        group.choices.clear();
        group.catalog_token = self.catalog.with_untracked(|c| c.snapshot.clone());
        self.download.set(None);
        if step == Step::Export && group.exportable {
            self.prepare_export(id, group.catalog_token.clone());
        }
        self.original.set(group.clone());
        self.draft.set(group);
        self.origin.set_value(step);
        self.review.set(GroupReview::default());
        self.error.set(String::new());
        self.step.set(step);
    }

    fn prepare_export(self, id: i64, snapshot: String) {
        self.request.update_value(|n| *n += 1);
        let request = self.request.get_value();
        self.work.set(Work::Reviewing);
        leptos::task::spawn_local(async move {
            let result = prepare_element_group_export(id, snapshot).await;
            if self.request.try_get_value() != Some(request) {
                return;
            }
            self.work.set(Work::Idle);
            match result {
                Ok(token) => self.download.set(Some(format!(
                    "/admin-api/element-groups/{id}/export?token={}",
                    urlencoding::encode(&token)
                ))),
                Err(error) => self.error.set(error_message(error)),
            }
        });
    }

    fn leave(self, step: Step) {
        if self.work.get_untracked() == Work::Saving {
            return;
        }
        self.request.update_value(|n| *n += 1);
        self.work.set(Work::Idle);
        self.download.set(None);
        self.error.set(String::new());
        self.step.set(step);
    }

    fn review(self) {
        self.request.update_value(|n| *n += 1);
        let request = self.request.get_value();
        let draft = self.draft.get_untracked();
        self.work.set(Work::Reviewing);
        self.error.set(String::new());
        leptos::task::spawn_local(async move {
            let result = review_element_group(draft).await;
            // A later choice, Back or Cancel supersedes any review in flight.
            if self.request.try_get_value() != Some(request) {
                return;
            }
            self.work.set(Work::Idle);
            match result {
                Ok(review) => {
                    let direct = self.step.get_untracked() == Step::Edit
                        && self.original.with_untracked(|g| g.channels.is_empty())
                        && review.ready
                        && !review.blocked;
                    self.review.set(review);
                    if direct {
                        self.apply();
                    } else if self.step.get_untracked() != Step::Review {
                        self.step.set(Step::Review);
                    }
                }
                Err(error) => {
                    self.review.update(|r| r.ready = false);
                    self.error.set(error_message(error));
                }
            }
        });
    }

    async fn refresh(self, receipt: Option<(i64, GroupReview)>) {
        // This write is final. A refresh failure must never invite a second insert.
        if let Ok(catalog) = load_element_groups().await {
            self.catalog.set(display_catalog(catalog));
            self.receipt.set(receipt);
        } else {
            #[cfg(target_arch = "wasm32")]
            let _ = window().location().reload();
        }
        self.step.set(Step::Closed);
    }

    fn delete(self) {
        let group = self.original.get_untracked();
        if self.step.get_untracked() != Step::Delete
            || self.work.get_untracked() != Work::Idle
            || group.id == 0
            || !group.channels.is_empty()
        {
            return;
        }
        self.work.set(Work::Saving);
        leptos::task::spawn_local(async move {
            match delete_unlinked_element_group(group.id, group.revision).await {
                Err(error) => self.error.set(error_message(error)),
                Ok(()) => self.refresh(None).await,
            }
            self.work.set(Work::Idle);
        });
    }

    fn apply(self) {
        let review = self.review.get_untracked();
        if self.work.get_untracked() != Work::Idle || !review.ready || review.blocked {
            return;
        }
        self.work.set(Work::Saving);
        self.error.set(String::new());
        let draft = self.draft.get_untracked();
        leptos::task::spawn_local(async move {
            match save_element_group(draft, review.token.clone()).await {
                Err(error) => {
                    self.error.set(error_message(error));
                    self.review.update(|r| r.ready = false);
                }
                Ok(id) => {
                    self.refresh(Some((id, review))).await;
                }
            }
            self.work.set(Work::Idle);
        });
    }
}

/// Keep duplicate and unnamed graphics distinguishable throughout the
/// editor, confirmation and export without exposing local file names.
fn display_catalog(mut catalog: GroupCatalog) -> GroupCatalog {
    let mut names = std::collections::BTreeMap::new();
    for graphic in &mut catalog.graphics {
        if graphic.name.trim().is_empty() {
            tr(T::UntitledItem).clone_into(&mut graphic.name);
        }
        *names
            .entry(graphic.name.trim().to_lowercase())
            .or_insert(0_u32) += 1;
    }
    for graphic in &mut catalog.graphics {
        if names[&graphic.name.trim().to_lowercase()] > 1 {
            graphic.name = format!("{} #{}", graphic.name, graphic.id);
        }
    }
    catalog
}

fn page_label(number: u16) -> String {
    format!("{} {number:03X}", tr(T::TeletextElementPageNumber))
}

fn group_icon() -> impl IntoView {
    view! {
        <span class=style::tile>
            <Icon name=IconName::Layers/>
        </span>
    }
}
