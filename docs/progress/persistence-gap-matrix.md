# Persistence coverage tracker

This progress artifact tracks repository and real-world decode coverage for the
138 ErsatzTV tables represented by `migrations/0001_initial.sql`.

## Image folder settings

ErsatzTV's `ImageBrowser.razor`, `GetImageFoldersHandler.cs` and
`EditImageFolderDurationDialog.razor` map to the image browser's server-rendered
folder section. Folder paths identify the hierarchy. A nullable seconds field
and Save submit a native form. Closing the section or leaving without saving
makes no write. The browser's existing selection island stays independent.
`UpdateImageFolderDurationHandler.cs` maps to the library repository's
transactional edit. `ImageFolderScanner.cs` maps to the local image upsert.
Both use the nearest setting within the library path. Scheduling treats a
missing value as 15 seconds.

## SQLite import verification

The 2026-12-21 check used a local ErsatzTV snapshot on Linux x64 and the
changes following `a9c5f5d0c`. With `ERSATZRS_REAL_WORLD_SQLITE` set, run
`./run.sh test -p ersatzrs-infra --test ersatztv_real_world_compat --run-ignored ignored-only real_world_ersatztv_sqlite_database_is_readable`.
The test attaches the source read-only, copies rows by column name into an
in-memory database at migration 0001, checks foreign keys on commit, detaches
the source and runs the remaining migrations on the copy. Current repository
queries require later columns, including FFmpeg profile HDR settings. This
procedure tests imported data and does not authorize upgrading a live EF file
in place.

All 138 tables matched. 66 contained rows, including one EF bookkeeping table.
72 were empty. The separate profile-specific Music Videos search test requires
a smart collection absent from this snapshot and provides no evidence here.
Neither private values nor paths are needed to reproduce the method.

## Admin write during a scan

On 2026-12-21 the matched Leptos server and local scanner used the same
temporary SQLite WAL database on Linux x64. A first scan linked the image
folder. A subsequent scan added 240 generated PNG files to 241 existing
images. After the row count reached 244, a POST to the image browser's
rendered Save action set 7.25 seconds. The redirect returned HTTP 302 and
the browser page returned HTTP 200 with a saved result. The scanner was
still running and the count had reached 246. It exited successfully.
A separate connection read back the override and all 481 metadata rows
at 7.25 seconds. Neither log contained a database lock error. This checks
an overlapping real scan and write. The deterministic writer contention
tests remain in `ersatzrs-infra/tests/write_transaction.rs`.

The scanner regression `image_folder_duration_survives_rescan_and_drives_scheduling`
covers an imported setting, a child override, clearing, rescanning and
scheduled duration. The image folder cases in
`tests/e2e/media-browser-actions.spec.ts` exercise save and clear in Chromium
and Firefox with and without JavaScript. The form fit at 320, 390 and 1280
CSS pixels in Chromium.

## How to read the inventory

Read and write columns name example production SQL modules under
`crates/ersatzrs-infra/src` or its `repositories` directory. `scanner/` refers to
`crates/ersatzrs-scanner/src`. These include parameterized table dispatch.
A write can be an insert, update, replace or delete. A read may be a join or
an ID lookup. Neither column implies full CRUD or a write to the snapshot.

The final column records the strongest verified import evidence for this
run. **Copied** means rows survived the initial copy and constraint check,
with no separate typed decode claimed, even where an indirect read might
occur. **Empty** cannot prove a decoder. Parent IDs and joined fields are
distinguished from direct repository decodes. Samples use ascending IDs.
The scheduling test also resolves up to ten named collections.

- [Scanner](parity/scanner.toml) owns the write-only Emby and Jellyfin path
  snapshots. Sync replaces these from provider library options. No persisted
  path-info reader was identified. Path replacements have separate SQL.
- [Search](parity/search-index.toml) reads the imported language lookup.
  No runtime writer was identified for this reference table.
- [Trakt lists](parity/trakt-lists.toml) were deliberately dropped.
  Migration `202608131200_addon_media_lists.sql` removes the three tables.
  EF history and lock tables are retained solely for schema compatibility.
- [Classic scheduling](parity/classic-scheduling.toml) owns rerun history.
  The Classic regressions exercise that state independently of this empty
  source table. Image overrides are likewise covered by the scanner fixture.

| Initial table | Read | Write | Snapshot evidence |
| --- | --- | --- | --- |
| `Actor` | `scheduling` | `plex` | Copied |
| `Artist` | `scheduling` | `scanner/lib` | Copied |
| `ArtistMetadata` | `scheduling` | `scanner/lib` | Copied |
| `Artwork` | `metadata_query` | `metadata` | Copied |
| `Block` | `block` | `block` | Empty |
| `BlockGroup` | `block` | `block` | Empty |
| `BlockItem` | `block` | `block` | Empty |
| `BlockItemGraphicsElement` | `block` | `block` | Empty |
| `BlockItemWatermark` | `block` | `block` | Empty |
| `Channel` | `channel` | `channel` | Enabled channels by ID and number |
| `ChannelWatermark` | `watermark` | `watermark` | Repository decode |
| `Collection` | `collection` | `collection` | Repository decode |
| `CollectionEnumeratorState` | `maintenance` | `playout` | Copied |
| `CollectionItem` | `collection` | `collection` | Related IDs |
| `ConfigElement` | `config` | `config` | Value by key |
| `Deco` | `playback` | `addon_media_list_sync` | Empty |
| `DecoBreakContent` | `scheduling` | `addon_media_list_sync` | Empty |
| `DecoGraphicsElement` | `playback` | `deco` | Empty |
| `DecoGroup` | `playout` | `addon_media_list_sync` | Empty |
| `DecoTemplate` | `next_engine/dependents` | `deco` | Empty |
| `DecoTemplateGroup` | `deco` | `deco` | Empty |
| `DecoTemplateItem` | `playback` | `deco` | Empty |
| `DecoWatermark` | `playback` | `deco` | Empty |
| `Director` | `scheduling` | `plex` | Copied |
| `EmbyCollection` | `provider_collection_refresh` | `provider_collections` | Empty |
| `EmbyConnection` | `maintenance` | `media_source` | Empty |
| `EmbyEpisode` | `playback` | `emby/persistence` | Empty |
| `EmbyLibrary` | `admin_libraries` | `media_source` | Empty |
| `EmbyMediaSource` | `admin_libraries` | `media_source` | Empty |
| `EmbyMovie` | `playback` | `emby/persistence` | Empty |
| `EmbyPathInfo` | — | `emby/persistence` | Empty |
| `EmbyPathReplacement` | `subtitles` | `media_source` | Empty |
| `EmbySeason` | `emby/persistence` | `emby/persistence` | Empty |
| `EmbyShow` | `emby/persistence` | `emby/persistence` | Empty |
| `Episode` | `scheduling` | `scanner/local_television` | Episode metadata join, first 25 |
| `EpisodeMetadata` | `scheduling` | `scanner/local_television` | First 25 |
| `FFmpegProfile` | `ffmpeg_profile` | `ffmpeg_profile` | Repository decode |
| `FillGroupEnumeratorState` | `maintenance` | `playout` | Empty |
| `FillerPreset` | `filler` | `filler` | Empty |
| `Genre` | `scheduling` | `plex` | Copied |
| `GraphicsElement` | `graphics` | `graphics` | Empty |
| `Image` | `scheduling` | `scanner/lib` | Empty |
| `ImageFolderDuration` | `image_folders` | `image_folders` | Empty |
| `ImageMetadata` | `scheduling` | `image_folders` | Empty |
| `JellyfinCollection` | `provider_collection_refresh` | `provider_collections` | Empty |
| `JellyfinConnection` | `maintenance` | `media_source` | Empty |
| `JellyfinEpisode` | `playback_stream_indexes` | `jellyfin/persistence` | Empty |
| `JellyfinLibrary` | `playback_stream_indexes` | `media_source` | Empty |
| `JellyfinMediaSource` | `admin_libraries` | `media_source` | Empty |
| `JellyfinMovie` | `playback_stream_indexes` | `jellyfin/persistence` | Empty |
| `JellyfinPathInfo` | — | `jellyfin/persistence` | Empty |
| `JellyfinPathReplacement` | `subtitles` | `media_source` | Empty |
| `JellyfinSeason` | `jellyfin/persistence` | `jellyfin/persistence` | Empty |
| `JellyfinShow` | `jellyfin/persistence` | `jellyfin/persistence` | Empty |
| `LanguageCode` | `scheduling` | — | Copied |
| `Library` | `library` | `library` | Repository decode |
| `LibraryFolder` | `library` | `scanner/library_folder` | Related IDs |
| `LibraryPath` | `library` | `library` | Related IDs |
| `LocalLibrary` | `media_source` | `media_source` | Subtype IDs |
| `LocalMediaSource` | `media_source` | `media_source` | Subtype IDs |
| `MediaChapter` | `scheduling` | `scanner/lib` | Copied |
| `MediaFile` | `scheduling` | `scanner/lib` | Copied |
| `MediaItem` | `scheduling` | `scanner/lib` | First 25 |
| `MediaSource` | `media_source` | `media_source` | Copied |
| `MediaStream` | `scheduling` | `scanner/lib` | Copied |
| `MediaVersion` | `scheduling` | `scanner/lib` | Copied |
| `MetadataGuid` | `audio_script` | `metadata` | Copied |
| `Mood` | `scheduling` | `scanner/lib` | Empty |
| `Movie` | `scheduling` | `scanner/lib` | Copied |
| `MovieMetadata` | `scheduling` | `scanner/lib` | First 25 |
| `MultiCollection` | `collection` | `collection` | Repository decode |
| `MultiCollectionItem` | `collection` | `collection` | Multi-collection editor |
| `MultiCollectionSmartItem` | `collection` | `collection` | Multi-collection editor |
| `MusicVideo` | `scheduling` | `scanner/lib` | Copied |
| `MusicVideoArtist` | `scheduling` | `scanner/lib` | Empty |
| `MusicVideoMetadata` | `scheduling` | `scanner/lib` | First 25 |
| `OtherVideo` | `scheduling` | `scanner/lib` | Copied |
| `OtherVideoMetadata` | `scheduling` | `scanner/lib` | Copied |
| `Playlist` | `collection` | `collection` | Empty |
| `PlaylistGroup` | `collection` | `collection` | Repository decode |
| `PlaylistItem` | `collection` | `collection` | Empty |
| `Playout` | `playout` | `playout` | Repository decode |
| `PlayoutAnchor` | `playout` | `playout` | Playout aggregate |
| `PlayoutBuildStatus` | `playout` | `playout` | Playout aggregate |
| `PlayoutGap` | `hls_worker` | `hls_worker` | Empty |
| `PlayoutHistory` | `playout` | `playout` | Empty |
| `PlayoutItem` | `playout` | `playout` | Full range, 1,766 rows |
| `PlayoutItemGraphicsElement` | `playout` | `playout` | Empty |
| `PlayoutItemWatermark` | `playout` | `playout` | Related IDs |
| `PlayoutProgramScheduleAnchor` | `playout` | `playout` | Related IDs |
| `PlayoutScheduleItemFillGroupIndex` | `playout` | `playout` | Empty |
| `PlayoutTemplate` | `playback` | `playout` | Empty |
| `PlexCollection` | `provider_collection_refresh` | `provider_collections` | Empty |
| `PlexConnection` | `maintenance` | `plex` | Empty |
| `PlexEpisode` | `plex` | `plex` | Empty |
| `PlexLibrary` | `provider_subtitles_plex` | `plex` | Empty |
| `PlexMediaFile` | `next_engine/source` | `plex` | Empty |
| `PlexMediaSource` | `provider_subtitles_plex` | `plex` | Empty |
| `PlexMovie` | `plex` | `plex` | Empty |
| `PlexOtherVideo` | `plex` | `plex` | Empty |
| `PlexPathReplacement` | `subtitles` | `media_source` | Empty |
| `PlexSeason` | `plex` | `plex` | Empty |
| `PlexShow` | `plex` | `plex` | Empty |
| `ProgramSchedule` | `program_schedule` | `program_schedule` | Repository decode |
| `ProgramScheduleAlternate` | `program_schedule` | `program_schedule` | Empty |
| `ProgramScheduleDurationItem` | `program_schedule` | `program_schedule` | Empty |
| `ProgramScheduleFloodItem` | `program_schedule` | `program_schedule` | Schedule subtype join |
| `ProgramScheduleItem` | `program_schedule` | `program_schedule` | Items per schedule |
| `ProgramScheduleItemGraphicsElement` | `graphics_attachments` | `graphics_attachments` | Empty |
| `ProgramScheduleItemWatermark` | `program_schedule` | `program_schedule` | Related IDs |
| `ProgramScheduleMultipleItem` | `program_schedule` | `program_schedule` | Schedule subtype join |
| `ProgramScheduleOneItem` | `program_schedule` | `program_schedule` | Schedule subtype join |
| `RemoteStream` | `scheduling` | `scanner/lib` | Copied |
| `RemoteStreamMetadata` | `scheduling` | `scanner/lib` | Copied |
| `RerunCollection` | `collection` | `collection` | Empty |
| `RerunHistory` | `scheduling` | `playout/publication` | Empty |
| `Resolution` | `admin_settings` | `admin_settings` | Repository decode |
| `ScheduleItemsEnumeratorState` | `playout` | `playout` | Playout aggregate |
| `Season` | `scheduling` | `scanner/local_television` | Episode metadata join, first 25 |
| `SeasonMetadata` | `scheduling` | `scanner/local_television` | Copied |
| `Show` | `scheduling` | `scanner/local_television` | Copied |
| `ShowMetadata` | `scheduling` | `scanner/local_television` | Copied |
| `SmartCollection` | `collection` | `collection` | Repository decode |
| `Song` | `scheduling` | `scanner/lib` | Empty |
| `SongMetadata` | `scheduling` | `scanner/lib` | Empty |
| `Studio` | `scheduling` | `plex` | Copied |
| `Style` | `scheduling` | `scanner/lib` | Empty |
| `Subtitle` | `subtitles` | `metadata` | Copied |
| `Tag` | `scheduling` | `metadata` | Copied |
| `Template` | `template` | `template` | Repository decode |
| `TemplateGroup` | `template` | `template` | Repository decode |
| `TemplateItem` | `template` | `template` | Empty |
| `TraktList` | — | — | Empty |
| `TraktListItem` | — | — | Empty |
| `TraktListItemGuid` | — | — | Empty |
| `Writer` | `scheduling` | `plex` | Copied |
| `__EFMigrationsHistory` | — | — | Copied, EF only |
| `__EFMigrationsLock` | — | — | Empty, EF only |
