use leptos::prelude::*;

use crate::admin::i18n::{tr, TextKey};
use crate::admin::server_fns::graphics_elements::{
    list_graphics_element_rows, GraphicsElementListRow,
};
use crate::admin::ui::primitives::resource_state::{
    admin_loading_resource_view, admin_result_view,
};

use crate::admin::ui::primitives::{
    page_header::{PageAction, PageHeader},
    row_actions::{RowActionLink, RowActions, RowIcon},
    table::{list_style, style as table_style, CompleteTable},
};

stylance::import_crate_style!(style, "src/admin/pages/graphics_elements/list.module.css");

#[component]
pub fn GraphicsElementsListPage() -> impl IntoView {
    let rows = Resource::new_blocking(|| (), |()| list_graphics_element_rows());

    view! {
        <div class=list_style::overview data-stitch-surface data-asset-list data-graphics-elements-page="list">
            <section class=list_style::panel>
                <PageHeader title=tr(TextKey::GraphicsElements)>
                    <PageAction
                        href="/graphics-elements/add"
                        label=tr(TextKey::AddGraphicsElement)
                        marker="add-graphics-element"
                    />
                </PageHeader>
                <p class=style::help>{tr(TextKey::GraphicsExistingDrawvgHelp)}</p>
                <p class=style::help>{tr(TextKey::GraphicsStreamRestartHelp)}</p>
                <Suspense fallback=admin_loading_resource_view>
                    {move || {
                        rows.get().map(|result| admin_result_view(result, graphics_elements_table))
                    }}
                </Suspense>
            </section>
        </div>
    }
}

fn graphics_elements_table(rows: Vec<GraphicsElementListRow>) -> AnyView {
    if rows.is_empty() {
        return view! {
            <p class=style::empty data-graphics-elements-empty>{tr(TextKey::NoGraphicsElements)}</p>
        }
        .into_any();
    }

    view! {
        <div class=table_style::wrapper>
            <div class=table_style::scroll>
                <CompleteTable
                    headers=vec![TextKey::Name, TextKey::GraphicsElementType, TextKey::Renderer]
                    attr:data-graphics-elements-table=""
                >
                    {rows.into_iter().map(graphics_element_row).collect_view()}
                </CompleteTable>
            </div>
        </div>
    }
    .into_any()
}

fn graphics_element_row(row: GraphicsElementListRow) -> impl IntoView {
    let name = if row.name.trim().is_empty() {
        tr(TextKey::UntitledItem).to_owned()
    } else {
        row.name
    };
    let kind = graphics_element_kind_label(row.kind);
    let renderer = row
        .renderer
        .map_or_else(|| tr(TextKey::Unavailable), renderer_label);

    view! {
        <tr
            class=table_style::tr
            data-graphics-element-row=row.id.to_string()
            data-graphics-element-kind=row.kind.to_string()
        >
            <td class=table_style::td_title><strong>{name.clone()}</strong></td>
            <td class=table_style::td data-label=tr(TextKey::GraphicsElementType)>
                <span class=style::kind>{kind}</span>
            </td>
            <td class=table_style::td data-label=tr(TextKey::Renderer) data-graphics-element-renderer>
                <span class=list_style::muted>{renderer}</span>
            </td>
            <td class=table_style::td_actions>
                <RowActions attr:role="group" attr:aria-description=name>
                    <RowActionLink
                        icon=RowIcon::Edit
                        href=format!("/graphics-elements/{}", row.id)
                        label=tr(TextKey::EditGraphicsElement)
                        attr:data-graphics-element-edit="true"
                    />
                </RowActions>
            </td>
        </tr>
    }
}

fn graphics_element_kind_label(kind: i32) -> &'static str {
    match kind {
        0 => tr(TextKey::GraphicsElementKindImage),
        1 => tr(TextKey::GraphicsElementKindText),
        2 => tr(TextKey::GraphicsElementKindSubtitle),
        3 => tr(TextKey::GraphicsElementKindMotion),
        4 => tr(TextKey::GraphicsElementKindScript),
        _ => tr(TextKey::Unavailable),
    }
}

fn renderer_label(renderer: ersatzrs_domain::TextGraphicsRenderer) -> &'static str {
    match renderer {
        ersatzrs_domain::TextGraphicsRenderer::Drawvg => tr(TextKey::DrawvgRendererOption),
        ersatzrs_domain::TextGraphicsRenderer::Drawtext => tr(TextKey::DrawtextRendererOption),
    }
}
