#![allow(clippy::too_many_lines)]
use crate::admin::ui::primitives::pagination::page_size_limit;
use leptos::prelude::*;

use crate::admin::i18n::{tr, TextKey};
use crate::admin::ui::primitives::empty_state::EmptyState;
use crate::admin::ui::primitives::pagination::PaginationControls;

stylance::import_crate_style!(pub(crate) list_style, "src/admin/ui/primitives/list.module.css");
// Server-rendered, unpaged lists use the same table and responsive card roles.
stylance::import_crate_style!(pub(crate) style, "src/admin/ui/primitives/table.module.css");

/// Server-rendered lists keep all their rows and native links. Reuse the
/// responsive table shell without a client resource, pager or loading state.
#[component]
pub(crate) fn CompleteTable(headers: Vec<TextKey>, children: Children) -> impl IntoView {
    view! {
        <table class=style::table>
            <thead class=style::thead>
                <tr>
                    {headers.into_iter().map(|key| view! {
                        <th scope="col" class=style::th>{tr(key)}</th>
                    }).collect_view()}
                    <th scope="col" class=style::th_actions>{tr(TextKey::Actions)}</th>
                </tr>
            </thead>
            <tbody>{children()}</tbody>
        </table>
    }
}

/// Where a column's value goes when the table collapses into cards on a
/// narrow container. On wide screens it only affects alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnRole {
    /// A labelled field: the card shows it as "label  value" with a fixed
    /// label column, so values line up from card to card.
    #[default]
    Field,
    /// A short identifier (such as a channel number) shown before the title;
    /// right-aligned with tabular digits.
    Lead,
    /// The row's name.
    Title,
    /// An image (logo, thumbnail) shown at the end of the card heading.
    Media,
}

/// A column definition for `PagedTable`.
pub struct Column<T: 'static> {
    pub header: &'static str,
    pub sort_key: Option<&'static str>,
    pub role: ColumnRole,
    pub render: Box<dyn Fn(&T) -> AnyView + Send + Sync>,
}

impl<T: 'static> Column<T> {
    pub fn new(
        header: &'static str,
        render: impl Fn(&T) -> AnyView + Send + Sync + 'static,
    ) -> Self {
        Self {
            header,
            sort_key: None,
            role: ColumnRole::Field,
            render: Box::new(render),
        }
    }

    /// Define a column whose parent resource implements the given sort key.
    pub fn sortable(
        header: &'static str,
        sort_key: &'static str,
        render: impl Fn(&T) -> AnyView + Send + Sync + 'static,
    ) -> Self {
        Self {
            header,
            sort_key: Some(sort_key),
            role: ColumnRole::Field,
            render: Box::new(render),
        }
    }

    /// Mark this column as the row's short identifier.
    #[must_use]
    pub fn lead(mut self) -> Self {
        self.role = ColumnRole::Lead;
        self
    }

    /// Mark this column as the row's title.
    #[must_use]
    pub fn title(mut self) -> Self {
        self.role = ColumnRole::Title;
        self
    }

    /// Mark this column as the row's image.
    #[must_use]
    pub fn media(mut self) -> Self {
        self.role = ColumnRole::Media;
        self
    }
}

const fn header_class(role: ColumnRole) -> &'static str {
    match role {
        ColumnRole::Lead => style::th_lead,
        _ => style::th,
    }
}

const fn cell_class(role: ColumnRole) -> &'static str {
    match role {
        ColumnRole::Field => style::td,
        ColumnRole::Lead => style::td_lead,
        ColumnRole::Title => style::td_title,
        ColumnRole::Media => style::td_media,
    }
}

/// Sort state shared between the parent and the table.
#[derive(Clone, PartialEq, Eq)]
pub struct SortState {
    pub column: Option<&'static str>,
    pub ascending: bool,
}

impl SortState {
    pub fn new() -> Self {
        Self {
            column: None,
            ascending: true,
        }
    }

    /// Toggle sort on the given column header; clicking the same column flips direction.
    pub fn toggle(&mut self, col: &'static str) {
        if self.column == Some(col) {
            self.ascending = !self.ascending;
        } else {
            self.column = Some(col);
            self.ascending = true;
        }
    }
}

/// Pagination parameters used by the parent to fetch data.
#[derive(Clone, PartialEq, Eq)]
pub struct PageParams {
    pub page: u32,
    pub page_size: u32,
    pub sort: SortState,
}

impl PageParams {
    pub fn new(page_size: u32) -> Self {
        Self {
            page: 0,
            page_size,
            sort: SortState::new(),
        }
    }
}

/// Moving back reloads the resource through its page dependency. Otherwise
/// refresh the same page. Read the rows untracked so this effect runs once.
pub(crate) fn refresh_after_delete<T: Send + Sync + 'static>(
    params: RwSignal<PageParams>,
    rows: LocalResource<Vec<T>>,
) {
    if params.get_untracked().page > 0
        && rows.with_untracked(|items| items.as_ref().is_some_and(|items| items.len() == 1))
    {
        params.update(|current| current.page -= 1);
    } else {
        rows.refetch();
    }
}

/// Type alias for a boxed row-action renderer, used in `PagedTable`.
pub type RowActionsRenderer<T> = Box<dyn Fn(&T) -> AnyView + Send + Sync>;

/// A paginated table of rows of type `T`.
#[allow(clippy::too_many_lines)]
#[component]
pub fn PagedTable<T>(
    /// The current (fetched) rows to display.
    rows: impl Get<Value = Option<Vec<T>>> + Clone + Send + Sync + 'static,
    /// Total item count across all pages (for footer).
    total: Signal<Option<u64>>,
    /// Shared page/sort params — the parent derives its resource key from this.
    params: RwSignal<PageParams>,
    #[prop(optional)] preference: Option<
        crate::admin::ui::primitives::pagination_preference::PageSizePreference<'static>,
    >,
    /// Column definitions.
    columns: Vec<Column<T>>,
    /// Optional: per-row actions rendered in a trailing cell.
    #[prop(default = None)]
    row_actions: Option<RowActionsRenderer<T>>,
) -> impl IntoView
where
    T: Clone + Send + Sync + 'static,
{
    let go_prev = Callback::new(move |()| {
        params.update(|p| {
            if p.page > 0 {
                p.page -= 1;
            }
        });
    });
    let go_next = Callback::new(move |()| {
        params.update(|p| {
            let total_items = total.get().unwrap_or(0);
            let max = total_items.saturating_sub(1) / page_size_limit(p.page_size);
            if u64::from(p.page) < max {
                p.page += 1;
            }
        });
    });

    view! {
        <div class=style::wrapper>
            <div class=style::scroll>
                <table class=style::table>
                    <thead class=style::thead>
                        <tr>
                            {columns.iter().map(|col| {
                                let header = col.header;
                                let th_class = header_class(col.role);
                                if let Some(sort_key) = col.sort_key {
                                    view! {
                                        <th
                                            scope="col"
                                            class=th_class
                                            aria-sort=move || {
                                                let sort = params.get().sort;
                                                if sort.column == Some(sort_key) {
                                                    if sort.ascending { "ascending" } else { "descending" }
                                                } else {
                                                    "none"
                                                }
                                            }
                                        >
                                            <button
                                                type="button"
                                                class=style::sort_button
                                                on:click=move |_| {
                                                    params.update(|p| {
                                                        p.sort.toggle(sort_key);
                                                        p.page = 0;
                                                    });
                                                }
                                            >
                                                {header}
                                                <span aria-hidden="true">
                                                    {move || {
                                                        let p = params.get();
                                                        if p.sort.column == Some(sort_key) {
                                                            if p.sort.ascending { "▲" } else { "▼" }
                                                        } else { "" }
                                                    }}
                                                </span>
                                            </button>
                                        </th>
                                    }.into_any()
                                } else {
                                    view! {
                                        <th scope="col" class=th_class>{header}</th>
                                    }.into_any()
                                }
                            }).collect_view()}
                            {row_actions.as_ref().map(|_| view! {
                                <th scope="col" class=style::th_actions>{tr(TextKey::Actions)}</th>
                            })}
                        </tr>
                    </thead>
                    <tbody>
                        {move || {
                            match rows.get() {
                                None => view! {
                                    <tr><td colspan="99" class=style::td_empty>
                                        {tr(TextKey::Loading)}
                                    </td></tr>
                                }.into_any(),
                                Some(items) if items.is_empty() => view! {
                                    <tr>
                                        <td colspan="99">
                                            <EmptyState
                                                title=tr(TextKey::EmptyListTitle)
                                                help=tr(TextKey::EmptyListHelp)
                                            />
                                        </td>
                                    </tr>
                                }.into_any(),
                                Some(items) => items.iter().map(|row| {
                                    let cells = columns.iter().map(|col| {
                                        view! {
                                            <td class=cell_class(col.role) data-label=col.header>
                                                {(col.render)(row)}
                                            </td>
                                        }
                                    }).collect_view();
                                    let action_cell = row_actions.as_ref().map(|ra| {
                                        view! {
                                            <td class=style::td_actions>
                                                {(ra)(row)}
                                            </td>
                                        }
                                    });
                                    view! {
                                        <tr class=style::tr>
                                            {cells}
                                            {action_cell}
                                        </tr>
                                    }
                                }).collect_view().into_any(),
                            }
                        }}
                    </tbody>
                </table>
            </div>
            // An empty list has nothing to page through; the empty state
            // explains the list instead of a "0–0" counter.
            <div
                class=style::pagination_footer
                style:display=move || if total.get() == Some(0) { "none" } else { "" }
            >
                <PaginationControls
                    page=Signal::derive(move || params.get().page)
                    total=total
                    page_size=Signal::derive(move || params.get().page_size)
                    on_previous=go_prev
                    on_next=go_next
                    on_page_size_change=Callback::new(move |value: u32| {
                        if let Some(preference) = preference { preference.save(value); }
                        params.update(|current| {
                            current.page_size = value;
                            current.page = 0;
                        });
                    })
                />
            </div>
        </div>
    }
}
