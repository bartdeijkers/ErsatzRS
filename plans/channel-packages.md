# Channel packages — Phase 11

[ADR 0152](../docs/adr/0152-channel-packages.md) owns the product decisions.
The [package reference](../docs/reference/channel-packages.md) owns the wire
format. See [milestones p11a through p11f](../docs/progress/milestones.toml)
for acceptance and evidence. P11F closed the original
[`channel-package-feed-import` debt](../docs/progress/parity-debt-archive.toml).

## Source map

ErsatzTV has no equivalent package UI, validators, handlers or persistence.
The extension composes existing ErsatzRS features.

- P11B. Parse the manifest and NDJSON in `ersatzrs-addon-contract`.
  Keep the offline command, decoding and archive inventory in
  `ersatzrs-infra`. The add-on ZIP installer writes executable packages.
  Channel uploads instead use a bounded in-memory inventory of declared
  files and never extract archive-selected paths.
- P11C. Reuse Channels editor defaults, logo storage and
  `repositories/graphics.rs`. Review number allocation and ownership
  inside the same transaction as the disabled channel, image references
  and package revision. Stage assets with host-generated names and
  recover interrupted staging. The channel number and display name
  cannot establish ownership.
- P11D. Route via `addon_source_routing::resolve_source_addon`. Check the
  chosen provider's permissions and required capability families
  separately. Resolve a source to one provider item before invoking
  `remote-stream.item.v2`. A package item ID is not a provider ID.
  Reuse the scanner's bounded enrichment path before publication,
  since staged playlists bypass interactive enrichment. Fill only missing
  metadata. Preserve feed order separately from provider grouping.
- P11D. Use the existing managed publication and scan machinery. Check
  list ownership before calling `add_or_refresh`, which can reuse an
  operator list. A queued import is not proof of readiness. Compose
  the resulting entries through existing scheduling and playout commands
  and attach image graphics using host-generated references.
- P11E. `channel_package/lifecycle.rs` controls replacement, HTTPS
  scheduling and detach. `programming/snapshot.rs` tracks accepted items.
  `playout/refresh.rs` reconciles playlist slots and schedules Classic
  refresh. Stale or failed work must preserve operator changes.
- P11F. Use the Channels toolbar and existing admin primitives for
  upload, review and lifecycle actions. Align availability groups with
  the add-on list editor. Keep the browser and plain form paths on the
  same use cases. Record route and hydration evidence in the owning TOMLs.

## Integration constraints

- Keep provider support separate from technical routing. ADR 0092
  withdraws the service used in the original proposal.
- Preserve the existing use-case boundary. Keep database and provider
  access in infrastructure, and project actionable, redacted failure
  states in Health as each runtime capability lands.
- Preserve the existing artwork and executable add-on contracts. Channel
  packages neither install add-ons nor grant them additional permissions.

## P11F programme report

The Channels administrator opens Manage packages and follows a channel's
programme link. The existing SSR wrapper renders a bounded list and
availability filters before ChannelsListIsland. Plain links select one
page and group. The shared button style and native management POST carry
the channel, revision and feed position for an individual retry. The host
projects safe fields through the application port. No provider payload,
source URL or archive becomes an island property. Show pending, empty,
failed and ready states and keep local programming distinct from a failed
candidate. Test recovery in Chromium and Firefox with JavaScript enabled
and disabled, long translations and a narrow viewport.

## P11C visual and hydration source map

The Channels list at `/channels` owns the secondary import action beside
Create. Its server-rendered page wrapper hosts the upload or review panel
above the existing list island. Reuse the page header and action styles.
The panel must fit a narrow screen, wrap long origins and hashes, present
the disabled state before confirmation and keep both actions reachable.
There is no upstream Razor layout or reference screenshot.

Use native forms for the preview, confirm and cancel actions under
`/admin-api/channels/packages/`. The application holds bounded, temporary
reviews scoped to this server instance. The review link and the one-use
confirmation token are distinct. Neither the ZIP nor its source URLs
cross the hydration boundary. Check the same native workflow with
JavaScript enabled and disabled, including stale forms and restart.
