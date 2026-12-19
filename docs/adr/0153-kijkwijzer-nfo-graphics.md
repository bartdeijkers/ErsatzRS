# ADR 0153: Read Kijkwijzer graphics from standard metadata

## Status

Accepted 2026-12-16

## Implementation

Implemented (metadata facets, graphics templates and XMLTV, 2026-12-16)

## Context

Jellyfin saves its official rating as `mpaa` and each library tag as a
separate `tag`. Graphics scripts run without filesystem access. A catalogue
keyed by file name can go stale and can confuse different editions.

## Decision

At graphics preparation time, read the selected local item's NFO directly
for templates and Lua. Resolve the persisted file and library together,
confine discovery to the library, bound file size, depth, node count and
waiting time, and reject DTDs. Expose `Nfo`, `SeasonNfo` and `ShowNfo` as
data with repeated child lists, attributes, text and the decoded XML.
Scripts keep their existing sandbox. See the [graphics examples](../../assets/graphics/README.md)
for the lookup rules and limits. Four optional discovery jobs can run
at once. A timed-out job holds its slot until the filesystem call finishes,
so a stalled library cannot exhaust the shared blocking pool.

For scanned metadata use the existing local NFO scan and Jellyfin provider fields. Keep local
precedence for the first valid movie NFO (same basename before `movie.nfo`)
and the existing `tvshow.nfo` and episode readers. No runtime reader looks
for a `.kijkwijzer` file. Migrate its contents into the metadata once.

Treat `NL-16` and `NL:16` as equivalent, including mixed case. Supported
ages are `AL`, `6`, `9`, `12`, `14`, `16` and `18`. Preserve the first spelling
on import and expose the bare age under the Kijkwijzer system in XMLTV.

For persisted media the scalar graphics variable `MediaItem_Kijkwijzer`
contains the first Dutch age and space-separated pictogram names, for
example `16 angst grof`. An episode's Dutch age takes precedence over its
show's. Combine episode and series tags. Recognise only `Kijkwijzer:` tags
with these names, once each in order of display priority:
`geweld`, `angst`, `seks`, `grof`, `discriminatie`, `drugs`, `gevaarlijk`.
An unknown Dutch age gives an empty string. Preserve existing variables.

## Consequences

New previews and graphics sessions see edits immediately. No generated
catalogue is required. The separate scalar and XMLTV follow library refreshes.
Remote items without a registered local file have no direct NFO. The overlay
controls the number and timing of pictograms. Missing warnings cannot be
inferred from genre, title, foreign ratings or a Dutch age alone.

## Alternatives Considered

A custom XML element would require separate support in metadata writers.

## References

- [Uniform media metadata facets](0062-uniform-media-metadata-facets.md)
- [Jellyfin NFO writer](https://github.com/jellyfin/jellyfin/blob/master/MediaBrowser.XbmcMetadata/Savers/BaseNfoSaver.cs)
