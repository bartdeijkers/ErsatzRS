mod addon_media_list;
mod addon_media_list_editor;
mod addon_media_list_lifecycle;
mod addon_media_list_source_probe;
mod admin_media;
mod admin_search;
mod admin_settings;
mod artwork;
mod block;
mod channel;
mod channel_listings;
mod collection;
mod config;
mod deco;
mod element_groups;
mod emby;
mod error;
mod ffmpeg_profile;
mod filler;
mod graphics;
mod jellyfin;
pub mod jukebox;
mod library;
pub mod local_scan;
mod managed_library_operation;
mod media_item;
mod media_source;
mod metadata;
mod playout;
mod program_schedule;
mod saved_search;
mod teletext_designs;
mod teletext_elements;
mod teletext_generations;
mod teletext_guide_refresh;
mod teletext_guide_source;
mod teletext_profiles;
mod teletext_publications;
mod television;
mod template;
mod troubleshooting;
mod watermark;

pub use addon_media_list::{
    AddonMediaListAdminForm, AddonMediaListAdminRow, AddonMediaListAdminSortDirection,
    AddonMediaListAdminSortField, AddonMediaListArtwork, AddonMediaListArtworkRole,
    AddonMediaListArtworkUpload, AddonMediaListAutoPublicationHold, AddonMediaListImportAction,
    AddonMediaListImportProgress, AddonMediaListItemAdminRow, AddonMediaListItemCounts,
    AddonMediaListItemDetail, AddonMediaListItemReviewEdit, AddonMediaListMetadataConflict,
    AddonMediaListNfoForm, AddonMediaListNfoMetadata, AddonMediaListNfoOwnership,
    AddonMediaListNfoPerson, AddonMediaListPreparationFailure,
    AddonMediaListPreparationFailureReason, AddonMediaListPublication,
    AddonMediaListPublicationBlocker, AddonMediaListPublicationBlockerKind,
    AddonMediaListPublicationContinuation, AddonMediaListPublicationReadiness,
    AddonMediaListReplacementCandidate, AddonMediaListRepository,
};
pub use addon_media_list_editor::{
    AddonMediaListEditorItem, AddonMediaListEditorMetadata, AddonMediaListEditorSave,
    AddonMediaListEditorSettings, AddonMediaListPlaybackBaseline,
};
pub use addon_media_list_lifecycle::{
    AddonMediaListArtifact, AddonMediaListDraftDiff, AddonMediaListDraftOptions,
    AddonMediaListImportCheckpoint, AddonMediaListImportLifecycle, AddonMediaListItemOptionValues,
    AddonMediaListItemTombstone, AddonMediaListLifecycleJob, AddonMediaListLifecycleRepository,
    AddonMediaListLifecycleSettings, AddonMediaListOptionItem, AddonMediaListOptionSchema,
    AddonMediaListOptionSchemaRef, AddonMediaListOptionValues, AddonMediaListPublishedOptions,
    AddonMediaListReferencePins, AddonMediaListResetImpact, AddonMediaListRevisionArtifacts,
    AddonMediaListRevisionDiff, AddonMediaListRevisionFile, AddonMediaListRevisionFileBlob,
    AddonMediaListRevisionItem, AddonMediaListRevisionRestoreFence, AddonMediaListRevisionSnapshot,
    AddonMediaListRevisionSummary, AddonProcessedArtifactPolicy, AddonToolMaintenanceAttempt,
    CreateAddonMediaListLifecycleJob, ADDON_LIST_DISK_WARNING_GB_BYTES,
    ADDON_LIST_TOTAL_DISK_WARNING_GB_DEFAULT, ADDON_LIST_TOTAL_DISK_WARNING_GB_KEY,
    PROCESSED_ARTIFACT_GLOBAL_BYTE_LIMIT_KEY, PROCESSED_ARTIFACT_MAX_CONCURRENCY_KEY,
    PROCESSED_ARTIFACT_MINIMUM_FREE_BYTES_KEY, PROCESSED_ARTIFACT_RETENTION_SECONDS_KEY,
};
pub use addon_media_list_source_probe::{
    AddonMediaListSourceProbe, AddonMediaListSourceProbeOutcome,
    AddonMediaListSourceProbeRepository, AddonMediaListSourceProbeState,
};
pub use admin_media::{
    AdminActorCard, AdminArtistDetail, AdminArtistMusicVideo, AdminAudioTrack,
    AdminCommentarySubtitle, AdminFacetedMediaDetail, AdminFacetedMediaKind, AdminMediaCard,
    AdminMediaInfoChapter, AdminMediaInfoKind, AdminMediaInfoStream, AdminMediaItemInfo,
    AdminMediaRepository, AdminMovieDetail, AdminMoviePlaybackSource, AdminMoviePlaybackStream,
    AdminOtherVideoDetail, AdminRemoteStreamChannel, AdminRemoteStreamDetail,
    AdminRemoteStreamOwner, AdminRemoteStreamPlaybackHealth, AdminRemoteStreamPlaybackHealthReason,
    AdminRemoteStreamPlaybackHealthStatus, AdminSeasonCard, AdminShowDetail,
};
pub use admin_search::{
    AdminSearchEnrichment, AdminSearchKind, AdminSearchRepository, AdminSearchSnapshot,
};
pub use admin_settings::{
    AdminSettingsRepository, SettingsMutation, SettingsOptionKind, SettingsSelectOption,
};
pub use artwork::{ArtworkReference, ArtworkRepository};
pub use block::{
    BlockAdminRow, BlockEditorOptionAdmin, BlockEditorOptionsAdmin, BlockGroupAdminRow,
    BlockItemAdmin, BlockRepository, NamedSmartShufflePreset,
};
pub use channel::{
    ChannelAdminListRow, ChannelEditorForm, ChannelEditorOptions, ChannelEditorState,
    ChannelLogoForm, ChannelMirrorOption, ChannelNumberRow, ChannelNumberSaveResult,
    ChannelNumberUpdate, ChannelRepository, ChannelSaveResult, ChannelSaveSideEffects,
    ChannelSelectOption, ChannelValidationError, ChannelValidationRow, ChannelValidationState,
    ChannelWatchProgramme, ChannelWatchState, EpgPreviewChannelState,
};
pub use channel_listings::{ChannelListingRepository, ChannelStreamingSpec};
pub use collection::{
    CollectionAdminRow, CollectionDetailAdmin, CollectionItemCardAdmin, CollectionMemberAdmin,
    CollectionRepository, MediaItemSuggestionAdmin, MultiCollectionAdmin, MultiCollectionAdminRow,
    MultiCollectionEditorOptions, MultiCollectionItem, MultiCollectionSelectOption,
    PlaybackOverrides, PlaylistAdminRow, PlaylistEditorAdmin, PlaylistEditorOptions,
    PlaylistGroupAdminRow, PlaylistItemAdmin, PlaylistItemInsert, PlaylistItemOption,
    RerunCollectionAdmin, RerunCollectionAdminRow, RerunCollectionEditorOptions,
    RerunCollectionReferenceKind, RerunCollectionSelectOption, SmartCollectionAdminRow,
};
pub use config::ConfigRepository;
pub use deco::{
    DecoAdminRecord, DecoAdminRow, DecoBreakContentAdmin, DecoEditorOptionsAdmin,
    DecoGroupAdminRow, DecoOptionAdmin, DecoPlaylistOptionAdmin, DecoRepository,
    DecoTemplateAdminRow, DecoTemplateGroupAdminRow, DecoTemplateItemAdmin,
};
pub use element_groups::{ElementGroupRepository, GroupArchive};
pub use emby::{
    EmbyActor, EmbyCollectionItem, EmbyCollectionMediaItem, EmbyCollectionMediaKind,
    EmbyCollectionMediaPage, EmbyCollectionPage, EmbyConnectionConfig, EmbyItemPage,
    EmbyLibrarySummary, EmbyMediaItem, EmbyPathInfo, EmbyPlaybackMetadata, EmbySeasonItem,
    EmbySeasonPage, EmbyService, EmbyShowItem, EmbyShowPage,
};
pub use error::{RepositoryError, Result};
pub use ersatzrs_domain::AddonMediaListAutoPublicationHoldReason;
pub use ffmpeg_profile::FfmpegProfileRepository;
pub use filler::FillerRepository;
pub use graphics::{
    parse_graphics_attachment_variables, validate_authored_graphics,
    validate_graphics_attachment_variables, GraphicsRenderPreview, GraphicsRenderPreviewRequest,
    GraphicsRepository, GraphicsTextPreview, GraphicsTextPreviewRequest,
};
pub use jellyfin::{
    JellyfinActor, JellyfinCollectionItem, JellyfinCollectionMediaItem,
    JellyfinCollectionMediaKind, JellyfinCollectionMediaPage, JellyfinCollectionPage,
    JellyfinConnectionConfig, JellyfinItemPage, JellyfinLibrarySummary, JellyfinMediaItem,
    JellyfinPathInfo, JellyfinPlaybackMetadata, JellyfinSeasonItem, JellyfinSeasonPage,
    JellyfinService, JellyfinShowItem, JellyfinShowPage,
};
pub use library::{
    AdminExternalCollectionRow, AdminImageFolder, AdminLibraryRow, LibraryRepository,
    LibraryScanTarget, MediaStateRevision,
};
pub use managed_library_operation::{
    AddonMediaListPublicationEnqueue, AddonMediaListPublicationEvent,
    AddonMediaListPublicationFailureCause, AddonMediaListPublicationHistory,
    AddonMediaListPublicationHistoryJob, AddonMediaListPublicationJob,
    AddonMediaListPublicationStatus, AddonMediaListReconcileEnqueue, AddonMediaListResetEnqueue,
    ManagedLibraryOperation, ManagedLibraryOperationClaim, ManagedLibraryOperationRepository,
    ManagedLibraryScanSpec,
};
pub use media_item::MediaItemRepository;
pub use media_source::{
    LibraryPreferenceAdmin, LocalLibraryAdmin, LocalLibraryAdminRow, LocalLibraryPathAdmin,
    ManagedAddonMediaSourceAdminRow, MediaSourceRepository, PathReplacementAdmin,
    PlexArtworkConnectionAdmin, ProviderMediaSourceDeclaration, RemoteConnectionAdmin,
    RemoteMediaSourceKind, RemoteServerInfo, RemoteSourceAdminRow,
};
pub use metadata::MetadataRepository;
pub use playout::{
    ActivePlayback, ActiveRemoteStream, PlayoutAlternateScheduleItemAdmin,
    PlayoutAlternateSchedulesAdmin, PlayoutCreateAdmin, PlayoutCreateChannelAdmin,
    PlayoutCreateScheduleAdmin, PlayoutDateFilterAdmin, PlayoutDecoAdmin, PlayoutDecoGroupAdmin,
    PlayoutDetailAdminItem, PlayoutKindEditorAdmin, PlayoutListAdminRow,
    PlayoutNestedChildOptionAdmin, PlayoutNestedOptionAdmin, PlayoutPendingWork, PlayoutRepository,
    PlayoutTemplateItemAdmin, PlayoutTemplatesAdmin, SequentialPlayoutAdmin,
};
pub use program_schedule::{
    ProgramScheduleRepository, ScheduleAdminForm, ScheduleAdminRow, ScheduleDeferredChange,
    ScheduleFillerOption, ScheduleItemAdmin, ScheduleItemOption, ScheduleItemOptions,
    ScheduleLanguageOption, SchedulePlaylistOption,
};
pub use saved_search::{SavedSearchAdminRow, SavedSearchRepository};
pub use teletext_designs::*;
pub use teletext_elements::TeletextElementRepository;
pub use teletext_profiles::*;
pub use television::{EpisodeCard, EpisodeMediaItemInfo, SeasonDetail, TelevisionRepository};
pub use template::{
    TemplateAdminRow, TemplateBlockAdmin, TemplateBlockGroupAdmin, TemplateGroupAdminRow,
    TemplateItemAdmin, TemplateRepository,
};
pub use troubleshooting::{
    BlockPlayoutHistoryAdmin, BlockPlayoutOptionAdmin, MpegTroubleshootingChannelAdmin,
    PlaybackChannelSummaryAdmin, PlaybackMediaSummaryAdmin, PlaybackSubtitleAdmin,
    PlaybackTroubleshootingAdmin, TroubleshootingBlockAdmin, TroubleshootingChannelSummaryAdmin,
    TroubleshootingFfmpegProfileSummaryAdmin, TroubleshootingOptionAdmin,
    TroubleshootingPreviewMediaAdmin, TroubleshootingRepository,
};
pub use watermark::WatermarkRepository;

pub use teletext_generations::{
    TeletextEffectiveGenerationSave, TeletextEffectiveGuideGenerationSave,
    TeletextGenerationMutation, TeletextGenerationRejection, TeletextGenerationRepository,
    TeletextGenerationSave, TeletextGuideGenerationCheck, TeletextGuideGenerationSave,
    TELETEXT_EFFECTIVE_GENERATION_ARTIFACT_VERSION,
    TELETEXT_EFFECTIVE_GUIDE_GENERATION_ARTIFACT_VERSION,
    TELETEXT_EFFECTIVE_LIFECYCLE_GENERATION_ARTIFACT_VERSION, TELETEXT_GENERATION_ARTIFACT_VERSION,
    TELETEXT_GUIDE_GENERATION_ARTIFACT_VERSION, TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION,
};
pub use teletext_guide_refresh::{
    teletext_guide_refresh_stale_ceiling, teletext_guide_refresh_status, TeletextGuideJobHealth,
    TeletextGuideRefreshCandidate, TeletextGuideRefreshClaim, TeletextGuideRefreshCurrent,
    TeletextGuideRefreshCurrentMetadata, TeletextGuideRefreshFailure,
    TeletextGuideRefreshOutputCheck, TeletextGuideRefreshOutputConfirmation,
    TeletextGuideRefreshRepository, TeletextGuideRefreshRole, TeletextGuideRefreshSeed,
    TeletextGuideRefreshSelection, TeletextGuideRefreshStatus, TeletextGuideRuntimeSnapshot,
    TeletextGuideRuntimeSnapshotMetadata, TeletextGuideRuntimeSnapshotSave,
    MAX_TELETEXT_GUIDE_REFRESH_BATCH, TELETEXT_GUIDE_RUNTIME_SNAPSHOT_VERSION,
};
pub use teletext_guide_source::{
    GuideReadCounter, GuideReadLimit, JukeboxTeletextSource, TeletextGuideGenerationQualification,
    TeletextGuideQualificationError, TeletextGuideSourceCheckLimits, TeletextGuideSourceFence,
    TeletextGuideSourceFenceError, MAX_TELETEXT_GUIDE_SOURCE_CHANNELS,
    MAX_TELETEXT_GUIDE_SOURCE_TEXT_BYTES, TELETEXT_GUIDE_CONTEXT_DIGEST_VERSION,
    TELETEXT_GUIDE_SOURCE_FENCE_VERSION,
};
pub use teletext_publications::{
    TeletextEffectivePublicationRequestSave, TeletextPublicationMutation,
    TeletextPublicationRejection, TeletextPublicationRepository, TeletextPublicationRequestSave,
};
