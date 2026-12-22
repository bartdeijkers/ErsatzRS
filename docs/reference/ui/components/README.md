# Admin UI component catalog

The catalog records reusable admin UI contracts and their actual repository
status. Component names describe semantic behavior, not only appearance.

## Status vocabulary

| Status | Meaning |
|---|---|
| Candidate | Repeated evidence exists, but the shared semantic and interaction contract is not settled or implemented |
| Implemented | A shared Rust/CSS surface exists; this does not imply broad adoption or complete accessibility evidence |
| Deprecated | A surface remains in source for migration or compatibility but must not be selected for new work |

Adoption is recorded separately as isolated, limited, or broad. Known gaps are
part of the contract until source and focused evidence close them.

## Catalog

| Component | Status | Adoption | Primary use |
|---|---|---|---|
| [Button and action link](button.md) | Implemented | Limited | Actions, navigation styled as an action, and icon-only actions |
| [Dialog](dialog.md) | Implemented | Broad | Modal decisions and delete confirmation |
| [Data table](data-table.md) | Implemented | Limited | Sortable, server-paged tabular data |
| [Pagination](pagination.md) | Implemented | Broad across `/media/*` | Range reporting, page size, and previous/next navigation |
| [Resource state](resource-state.md) | Implemented | Broad | Stable loading, ready, empty, and failed resource markup |
| [Section disclosure](disclosure.md) | Candidate | Add-on list task pages | Optional task groups and supporting details using native details/summary |
| [Help disclosure](help-disclosure.md) | Implemented | Teletext uploads, add-on permissions and graphics previews | Explicitly labelled tips and supporting explanations using native details/summary |
| [Navigation drawer](navigation-drawer.md) | Implemented | Global shell | Responsive primary admin navigation with keyboard-safe disclosure |
| [Programme guide](programme-guide.md) | Implemented | EPG preview and channel player | Shared timeline with sticky headers and time-based navigation |
| [Settings route tabs](settings-route-tabs.md) | Implemented | Broad across Settings | Settings subpage navigation without expanding the global drawer |
| [System route tabs](system-route-tabs.md) | Implemented | Every `/system/*` page | Support subpage navigation without expanding the global drawer |
