# Data table

**Status:** Implemented
**Adoption:** Limited

## Sources

- [`table.rs`](../../../../crates/ersatzrs-web/src/admin/ui/primitives/table.rs)
- [`table.module.css`](../../../../crates/ersatzrs-web/src/admin/ui/primitives/table.module.css)
- [`list.module.css`](../../../../crates/ersatzrs-web/src/admin/ui/primitives/list.module.css)

## Interface

`PagedTable<T>` receives the current optional row set, optional total count,
reactive `PageParams`, column definitions, and optional row actions.
`PageParams` contains a zero-based page, page size, and `SortState`.
`CompleteTable` takes translated column keys and server-rendered rows.
It appends the Actions heading and renders all rows without a page resource.

## Current behavior

- The component renders native table, heading, row, and cell elements.
- Sortable headings use a button and expose `aria-sort`. The Channels list
  retains server order and has no sortable headings.
- Loading and empty results occupy a full-width table row.
- A trailing action column is present when a row-action renderer is supplied.
- At container widths up to 48rem the same rows become cards. Channels
  uses the whole card width for metadata and actions on very narrow screens.
- The footer reports rows per page, the visible range, total items, and
  previous/next controls.

## Current evidence and limitations

- Channels, FFmpeg profiles and watermarks keep their paged resources.
  Deleting the last row on a later page returns to the preceding page.
  Changing the disabled-channel filter resets the page and keeps Next
  disabled until the new total arrives.
  Graphics and teletext use `CompleteTable` with native edit links.
- Local libraries page the combined list of libraries and managed add-on
  storage. Jellyfin, the scan list and external collections use
  `CompleteTable` to keep all sources and scan progress available.
- The add-on manager uses `CompleteTable` for installations, offers and
  updates. The list overview uses the responsive cell styles with its own
  native sort forms, warning filter and page links. Its workspace retains
  editable item rows and the draft form.
- Channels uses localized action names with the channel name appended.
  Hidden actions retain their slots and stay outside the tab order.
- Previous and next controls have localized accessible names.
- The shared page-size selector offers numeric sizes and All; choosing a size
  resets the page. All is represented by zero and consumers fetch every row.
- Loading and empty states are covered locally; an error state belongs to the
  surrounding resource boundary.
- Channels and these four lists opt into shared list styles. Only Channels
  reserves space for the leading channel number and seven action slots.
  The other four lists describe each action group with the row name.
