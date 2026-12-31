use ersatzrs_addon_contract::{AddonOperationError, ADDON_OPERATION_ERROR_MARKER};
use leptos::prelude::*;

use crate::admin::server_fns::settings::SelectOption;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiLanguage {
    code: &'static str,
}

pub struct LanguageDefinition {
    pub code: &'static str,
    pub label: &'static str,
    pub aliases: &'static [&'static str],
    pub strings: &'static dyn LanguageStrings,
}

impl UiLanguage {
    #[allow(non_upper_case_globals)]
    pub const English: Self = Self { code: "en-us" };
    #[allow(non_upper_case_globals)]
    pub const Polish: Self = Self { code: "pl" };
    #[allow(non_upper_case_globals)]
    pub const PortugueseBrazil: Self = Self { code: "pt-br" };
    #[allow(non_upper_case_globals)]
    pub const Dutch: Self = Self { code: "nl" };
    #[allow(non_upper_case_globals)]
    pub const French: Self = Self { code: "fr-fr" };

    pub const fn code(self) -> &'static str {
        self.code
    }

    pub fn label(self) -> &'static str {
        language_definition_for(self).label
    }

    pub fn from_config(value: &str) -> Self {
        let normalized = normalize_language_input(value);
        crate::admin::languages::LANGUAGES
            .iter()
            .find(|language| language.matches(&normalized))
            .map_or(Self::English, |language| Self {
                code: language.code,
            })
    }
}

/// Select an add-on translation for the UI, preferring the exact region,
/// then the base language, before falling back to English or the first label.
pub(crate) fn manifest_text(
    values: &std::collections::BTreeMap<String, String>,
    language: UiLanguage,
) -> Option<&str> {
    let code = language.code();
    let primary = code.split('-').next().unwrap_or(code);
    let lookup = |tag: &str| values.iter().find(|(key, _)| key.eq_ignore_ascii_case(tag));
    let regional = |primary: &str| {
        values.iter().find(|(key, _)| {
            key.split(['-', '_'])
                .next()
                .is_some_and(|tag| tag.eq_ignore_ascii_case(primary))
        })
    };
    lookup(code)
        .or_else(|| lookup(primary))
        .or_else(|| regional(primary))
        .or_else(|| lookup("en-US"))
        .or_else(|| lookup("en"))
        .or_else(|| regional("en"))
        .or_else(|| values.first_key_value())
        .map(|(_, value)| value.as_str())
}

impl LanguageDefinition {
    fn matches(&self, value: &str) -> bool {
        value == self.code || self.aliases.contains(&value)
    }
}

pub fn normalize_ui_language(value: &str) -> String {
    UiLanguage::from_config(value).code().to_owned()
}

pub fn supported_ui_language_options() -> Vec<SelectOption> {
    crate::admin::languages::LANGUAGES
        .iter()
        .map(|language| SelectOption {
            value: language.code.to_owned(),
            label: language.label.to_owned(),
        })
        .collect()
}

fn normalize_language_input(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum TextKey {
    ShowExplanation,
    HideExplanation,
    Center,
    FilePath,
    Format,
    GraphicsAuthoringInvalid,
    GraphicsAuthoringPreviewFailed,
    GraphicsBaseStyle,
    GraphicsDisappear,
    GraphicsEndBehavior,
    GraphicsEpgEntries,
    GraphicsExport,
    GraphicsFixedSize,
    GraphicsFontDirectory,
    GraphicsFontFamily,
    GraphicsFontSize,
    GraphicsGeometry,
    GraphicsHold,
    GraphicsHoldSeconds,
    GraphicsLineHeight,
    GraphicsLoop,
    GraphicsLuaCommand,
    GraphicsMissingFont,
    GraphicsMissingMedia,
    GraphicsMissingVariable,
    GraphicsPixelX,
    GraphicsPixelY,
    GraphicsPreviewVariables,
    GraphicsRealPreview,
    GraphicsScaleWidth,
    GraphicsScriptArgs,
    GraphicsSourceContent,
    GraphicsStartSeconds,
    GraphicsTextAlign,
    GraphicsTextColor,
    GraphicsTextFit,
    GraphicsTextWidth,
    GraphicsWrap,
    GraphicsYaml,
    Left,
    None,
    PixelFormat,
    ProgrammeSeekSeconds,
    Right,
    GraphicsDrawvgTypography,
    GraphicsDrawtextTypography,
    GraphicsGeometryHelp,
    GraphicsJpegXlHelp,
    GraphicsLuaHelp,
    GraphicsRealPreviewHelp,
    GraphicsYamlHelp,

    ItemDetailsNotRequested,
    ItemDetailsFailed,
    ItemDetailsRetry,
    ItemProviderPlayback,

    ItemPosition,
    ItemPrevious,
    ItemNext,
    ItemBack,
    ItemTools,
    ItemEpisodePosition,
    ItemNumbered,
    ItemUnnumberedHelp,
    ItemNumberingHelp,
    ItemMetadata,
    ItemMetadataHelp,
    ItemSaveHelp,
    ItemEditNumbering,
    ItemReplacementHelp,
    ItemReplacementPending,
    ItemSearchReplacement,
    ItemRemoveReplacement,
    ItemInformation,
    ItemInformationHelp,
    ItemSavedToolsHelp,
    ItemViewMedia,
    ItemSavedValue,
    ItemFromList,
    ItemUseListSetting,
    ItemOverride,
    ItemPackageDefault,
    ItemPreviewOptions,
    ItemAccessActive,
    OpenItemInNewTab,
    BulkItemsToChange,
    BulkScopeHelp,
    BulkDetectSeasons,
    BulkFirstSeason,
    BulkReviewChanges,
    BulkPreviewSaves,
    BulkPreviewNothing,
    BulkApplyNumbering,
    BulkApplyChanges,
    BulkCancelPreview,
    ActiveFilter,

    AddonWorkspaceLengthFilter,
    AddonWorkspaceMinimumLength,
    AddonWorkspaceMaximumLength,
    AddonWorkspaceUnknownLength,
    AddonWorkspaceLengthHelp,
    AddonWorkspaceReviewLatest,
    AddonWorkspaceReviewRetained,
    AddonWorkspaceStreamHelp,
    AddonWorkspaceDownloadHelp,
    AddonWorkspaceNewHelp,
    AddonWorkspaceNoOptions,
    AddonWorkspaceSizeLimit,
    AddonWorkspaceItems,
    AddonWorkspaceSettings,
    AddonWorkspacePlayback,
    AddonWorkspaceActivity,
    AddonWorkspaceSections,
    AddonWorkspaceSaveSettings,
    AddonWorkspaceSaveItem,
    AddonWorkspaceSaveNumbering,
    AddonWorkspacePublish,
    AddonWorkspacePublished,
    AddonWorkspacePending,
    AddonWorkspacePreparationRequired,
    AddonWorkspaceListBlockers,
    AddonWorkspaceBlockedItems,
    AddonWorkspaceRecheckDraft,
    AddonWorkspacePreparing,
    AddonWorkspaceAddIncomplete,
    AddonWorkspacePreparationFailed,
    AddonWorkspaceIncludeSelected,
    AddonWorkspaceExcludeSelected,
    AddonWorkspaceInclusionHelp,
    AddonWorkspacePublicationFailed,
    AddonWorkspacePublicationRestoredHelp,
    AddonWorkspaceParentMetadataPreserved,
    AddonWorkspaceImporting,
    AddonWorkspaceImportingHelp,
    AddonWorkspaceImportSteps,
    AddonWorkspaceChooseProvider,
    AddonWorkspaceExcluded,
    AddonWorkspaceSort,
    AddonWorkspaceAscending,
    AddonWorkspaceDescending,
    AddonWorkspaceItemDate,
    AddonWorkspaceSelectVisible,
    AddonWorkspaceDeselectVisible,
    AddonWorkspaceSelectFirst,
    AddonsNoneInstalled,
    AddonsNoneAvailable,
    AddonsSetupHelp,
    AddonConfigurationSavedRecheck,
    AddonCheckRequired,
    AddonCheckPending,
    RetryPreparation,
    PreparationFailedItems,
    PreparationFailureFailed,
    PreparationFailureInputChanged,
    PreparationFailureInvalidRequest,
    PreparationFailureCancelled,
    PreparationFailureAttemptsExhausted,
    PreparationFailureStorageFull,
    PreparationFailureUnsupported,
    PreviousSavedRevision,
    AddonWorkspacePreparationActivity,
    AddonWorkspaceBulk,
    AddonWorkspaceSelection,
    AddonWorkspaceOffPage,
    AddonWorkspaceDiscard,
    AddonWorkspaceSelected,
    AddonWorkspaceMatching,
    AddonWorkspacePage,
    AddonWorkspaceAccess,
    AddonWorkspaceRetained,
    PreparationTasks,
    PreparationAffectedItems,
    PreparationIntervals,
    PreparationDownloads,
    PreparationSubtitles,
    PreparationQueued,
    PreparationRunning,
    PreparationWaiting,
    PreparationNotQueued,
    LastActivity,
    AddonAccessUnknownFailure,

    TechnicalDetails,
    AddonPermissionNetworkHelp,
    AddonPermissionMediaHelp,
    AddonPermissionFfmpegHelp,
    AddonPermissionCommandHelp,

    AddonWorkspaceSaveConflict,
    AddonWorkspaceSaveInvalid,
    AddonWorkspaceSaveStorage,
    AddonWorkspaceLoadIncomplete,

    AddonWorkspaceNavigation,
    AddonWorkspaceSeasonOnly,
    AddonWorkspaceSeasonPerYear,
    AddonWorkspaceYearDatesIncomplete,
    AddonWorkspacePageSize,

    AddonAccessTest,
    AddonAccessHelp,
    AddonAccessSaveFirst,
    AddonAccessError,
    AddonAccessNotChecked,
    AddonAccessQueued,
    AddonAccessRunning,
    AddonAccessWaiting,
    AddonAccessCancelled,
    AddonAccessStale,
    AddonAccessAccessible,
    AddonAccessProfileUnavailable,
    AddonAccessProfileLocked,
    AddonAccessDecryptionFailed,
    AddonAccessRestricted,
    AddonLocalPlaybackAvailable,
    AddonDerivedMetadataLimited,
    AddonOptionSchemaChanged,
    AddonAccessNextAttempt,
    AddonAccessExpires,
    AddonAccessRefresh,
    AddonOptionsCurrentFilter,
    AddonOptions,
    AddonOptionsDraftHelp,
    AddonOptionsProvisional,
    AddonOptionsListDefault,
    AddonOptionsInherited,
    AddonOptionsOverride,
    AddonOptionsFiniteOnly,
    AddonOptionsResetPackage,
    AddonOptionsResetList,
    AddonOptionsMixed,
    AddonOptionsPreviewHelp,
    AddonOptionsBefore,
    AddonOptionsAfter,
    AddonOptionsConflict,
    AddonOptionsNone,
    Addon,
    JukeboxWorker,
    JukeboxEncoding,
    JukeboxIslands,
    JukeboxIslandHint,
    JukeboxFirst,
    JukeboxLast,
    JukeboxSwap,
    JukeboxDeskClips,
    JukeboxDeskContent,
    JukeboxDeskIntervals,
    JukeboxDeskFind,
    JukeboxDeskOwn,
    JukeboxDeskRanges,
    JukeboxDeskHint,
    JukeboxDeskSelected,
    JukeboxDeskOtherPage,
    JukeboxDeskMove,
    JukeboxDeskInsert,
    JukeboxDeskExchange,
    JukeboxDeskShift,
    JukeboxDeskChanges,
    JukeboxDeskSave,
    JukeboxDeskPage,
    JukeboxDeskPaste,
    JukeboxDeskNextFree,
    JukeboxDeskPrevFree,
    JukeboxDeskCode,
    JukeboxDeskReady,
    JukeboxDeskWithdraw,
    JukeboxDeskDraftHint,
    JukeboxDeskExchangeHint,
    JukeboxDeskFree,
    JukeboxDeskSource,
    JukeboxRearrange,
    JukeboxRearrangeHelp,
    JukeboxRearrangeInvalid,
    JukeboxStart,
    JukeboxAssign,
    JukeboxBulk,
    JukeboxOccupied,
    JukeboxRange,
    JukeboxCooldowns,
    JukeboxVideoMinutes,
    JukeboxArtistMinutes,
    JukeboxCooldownHint,
    JukeboxCooldownEffective,
    JukeboxRequestGraphic,
    JukeboxShowRequestQr,
    JukeboxPageDefaultTitle,
    JukeboxPageDefaultPrompt,
    JukeboxPageCodeLabel,
    JukeboxPageCodeHint,
    JukeboxPageContinue,
    JukeboxPageConfirmHeading,
    JukeboxPageConfirmRequest,
    JukeboxPageOtherCode,
    JukeboxPageAvailableVideos,
    JukeboxPageUnknownCode,
    JukeboxPageInvalidCode,
    JukeboxPageRateLimited,
    JukeboxPageChanged,
    JukeboxPageCookies,
    JukeboxPageClosed,
    JukeboxPageYourRequest,
    JukeboxPageStepReceived,
    JukeboxPageStepApproved,
    JukeboxPageStepQueued,
    JukeboxPageStepOnTv,
    JukeboxPageStepStopped,
    JukeboxPageAroundTime,
    JukeboxPageWaitingApproval,
    JukeboxPageWaitingSlot,
    JukeboxPageDelayed,
    JukeboxScheduleFailed,
    JukeboxUnconfirmed,
    JukeboxEmptyQueue,
    JukeboxRecentFinished,
    JukeboxPageCooling,
    JukeboxPagePlayingNow,
    JukeboxPagePlayedAt,
    JukeboxPageAlreadyQueued,
    JukeboxPageNotApproved,
    JukeboxPageCancelled,
    JukeboxPageExpired,
    JukeboxPageFailed,
    JukeboxPageAutoRefresh,
    JukeboxPageUpdateNow,
    JukeboxPageRequestAnother,
    JukeboxPageYourRequests,
    JukeboxPageCodeNumber,
    JukeboxRequestPageTheme,
    JukeboxRequestPageThemeDefault,
    JukeboxBuiltinDefault,
    JukeboxCooldownInvalid,
    JukeboxInvalid,
    JukeboxChanged,
    JukeboxSelectAll,
    JukeboxCollections,
    JukeboxPrepareCollection,
    JukeboxChannel,
    JukeboxPublish,
    JukeboxAutoApproval,
    JukeboxOpenViewer,
    JukeboxRequests,
    JukeboxApprove,
    JukeboxReject,
    JukeboxPending,
    JukeboxAccepted,
    JukeboxRejected,
    JukeboxQueued,
    JukeboxPlayed,
    JukeboxCancelled,
    JukeboxPublishHint,
    JukeboxNoAddon,
    JukeboxCodes,
    JukeboxAttach,
    JukeboxEnableHint,
    JukeboxNoEligible,
    JukeboxFull,
    JukeboxStale,
    JukeboxUnavailable,
    PrimaryFeature,
    MovieExtra,
    NeedReview,
    ReviewRecommended,
    PublicationReadiness,
    PublicationBlockers,
    PublicationActivity,
    PublicationJobs,
    PublicationEvents,
    NoPublicationActivity,
    CopyRedactedDiagnostics,
    DownloadRedactedDiagnostics,
    RedactedDiagnosticsCopied,
    PublicationGeneration,
    CorrelationId,
    TargetPublishedRevision,
    RelatedOperation,
    FilesystemTransition,
    RetryClass,
    RecoveryAction,
    OperatingSystemErrorCode,
    PublicationOutcome,
    PublicationExpired,
    EventExistingJobAdopted,
    EventEnqueued,
    EventLeaseWaitStarted,
    EventLeaseAcquired,
    EventLeaseReclaimed,
    EventPhaseAdvanced,
    EventChildScanStarted,
    EventChildScanCompleted,
    EventChildScanFailed,
    EventOriginalFailure,
    EventRecoveryFailure,
    EventRetryScheduled,
    EventRecoveryRequested,
    EventCompleted,
    EventHistoryTruncated,
    TriggerAutomaticRefresh,
    TriggerOperator,
    TriggerRestoreRevision,
    TestSource,
    TestSourceHelp,
    SourceTestQueued,
    SourceTestRunning,
    SourceTestStale,
    SourceAvailable,
    SourceUnsupported,
    SourceTestFailed,
    SourceRevision,
    LastSuccessfulPlayoutBuild,
    PlayoutRefreshPending,
    PlayoutRefreshFailed,
    PlayoutSourceCheckPending,
    PlayoutSourceCheckFailed,
    FirstPageComplete,
    ProviderIdentity,
    ReturnedFirstPageItems,
    ProviderTotalItemCount,
    DraftChanges,
    ExactDraftDiffHelp,
    DraftDiffUnavailable,
    MetadataChanges,
    ExcludedItems,
    Conflicts,
    PendingRemovals,
    PendingRemovalHelp,
    Reappearances,
    RemovalCandidates,
    ConfirmRemoval,
    RemovalConfirmed,
    RemovalConfirmationFailed,
    RevisionHistory,
    RevisionHistoryHelp,
    NoRevisionHistory,
    Revision,
    CompareRevisions,
    RestoreRevision,
    RestoreRevisionWarning,
    RestoreRevisionQueued,
    RestoreRevisionFailed,
    PublishedItems,
    GeneratedPlaylists,
    ActiveOrFuturePlayouts,
    EffectiveOptions,
    Files,
    Artifacts,
    Added,
    Removed,
    Changed,
    FilesystemPreviousBackedUp,
    FilesystemCandidateCommitted,
    FilesystemPreviousRestored,
    FilesystemProjectionRestored,
    FilesystemRevisionVerified,
    FilesystemCleanupCompleted,
    RetryTransientRecovery,
    ErrorFilesystemIo,
    ErrorPermissionDenied,
    ErrorSharingViolation,
    ErrorUnsafeFilesystemState,
    ErrorInvalidPublicationMarker,
    ErrorPublicationIntegrity,
    OutcomePublished,
    OutcomeRestoredAfterFailure,
    ReviewRecommendations,
    OptionalDetails,
    DraftSaved,
    SavedRevision,
    PublishList,
    PreparePublication,
    ProcessedMediaRequired,
    ProcessedMediaQueued,
    PreparingProcessedMedia,
    PreparingPublication,
    Publishing,
    PublicationQueued,
    RestoringPublication,
    Published,
    PublishSavedRevisionHelp,
    ChangesSavedImmediately,
    ReviewItem,
    ShowFullDescription,
    ShowLess,
    ImportAList,
    ImportOverview,
    AddonContextSelected,
    CompletedIn,
    NoPublicationBlockers,
    BlockerOverviewIncomplete,
    BlockerPublicationInProgress,
    BlockerRecoveryRequired,
    BlockerCollectionTitleMissing,
    BlockerInvalidArtwork,
    BlockerNoIncludedItems,
    BlockerMoviePrimaryCount,
    BlockerPlaybackDecisionRequired,
    BlockerPlaybackDetailsUnavailable,
    BlockerPlaybackDetailsFailed,
    BlockerUnavailableWithoutReplacement,
    BlockerItemTitleMissing,
    BlockerSeasonEpisodeMissing,
    BlockerArtistMissing,
    PublishUnsavedChanges,
    PublicationBlocked,
    PublishBlocked,
    RetryRecovery,
    RestorePreviousRevision,
    PublicationPhase,
    PublicationAttempts,
    LastProgress,
    FailureReason,
    RestrictedItemsExcluded,
    RecoveryQueued,
    RecoveryFailed,
    PhaseAwaitingLease,
    PhaseStaging,
    PhaseScanning,
    PhaseCommitting,
    PhaseRestoringFiles,
    PhaseRestoringProjection,
    PhaseReconciling,
    PhaseVerifying,
    PhaseCleaningUp,
    PhaseComplete,
    InstallLeavesDisabled,
    EnableActivatesPermissions,
    FirstAired,
    LoadItemDetailsAfterPublishing,
    LoadItemDetailsHelp,
    OverviewOnlyManualDetailsHelp,
    PlaybackDetailsQueued,
    PublishAgainAfterDetails,
    FetchDetails,
    DetailsQueued,
    DetailsLoading,
    RetryDetails,
    DetailsComplete,
    DetailsSkipped,
    FindingProgrammes,
    CheckingOverview,
    ReadyToReview,
    LoadingItemDetails,
    WaitingForProvider,
    OverviewOnly,
    PauseImport,
    ResumeImport,
    RetryImportNow,
    EmptyImportNeedsRetry,
    EmptyImportRetryHelp,
    CancelImport,
    OtherPageItemsAffected,
    ElapsedTime,
    LastSuccessfulProgress,
    EstimatedRemainingTime,
    PlaybackBehavior,
    UseProviderValue,
    FiniteMedia,
    LiveSource,
    ProviderValueChanged,
    ApplyToSelected,
    ApplyToAllRemoteStreams,
    SelectItem,
    NumberEpisodes,
    NumberEpisodesHelp,
    FirstEpisode,
    NumberToAssign,
    AllRemaining,
    ReplaceExistingEpisodeNumbers,
    AutoDetectSeasons,
    AutoDetectSeasonsHelp,
    MinimumSeasonGapDays,
    NumberingStartsAt,
    FirstIncludedItem,
    StartWithFirstItem,
    StartHere,
    SaveSeasonEpisode,
    BulkEdit,
    Scope,
    AllItems,
    CurrentPage,
    ItemsNeedingReview,
    KeepCurrentValue,
    UndoLastChange,
    Undo,
    ChangeUndone,
    MetadataConflicts,
    MetadataConflictsHelp,
    PreviousProviderValue,
    NewProviderValue,
    OperatorValue,
    Discovered,
    Examined,
    ArchivedSkipped,
    Emitted,
    EditMetadata,
    OneTagPerLine,
    OriginalTitle,
    ReleaseDate,
    Year,
    SortTitle,
    MovieFilesAndExtras,
    MovieFilesAndExtrasHelp,
    EpisodesMetadataHelp,
    MusicVideosMetadataHelp,
    OtherVideosMetadataHelp,
    SongsMetadataHelp,
    ImagesMetadataHelp,
    RemoteStreamsMetadataHelp,
    CastAndCredits,
    OneCreditPerLine,
    Poster,
    Artwork,
    PublishMetadata,
    IncludeItem,
    IncludeInPublication,
    MetadataDraftNotice,
    ApplyToAllItemsPrompt,
    TelevisionEpisode,
    CollectionTypeAuto,
    CurrentLibraryType,
    CollectionTypeChangeHelp,
    NonPlayableItems,
    UnknownItems,
    PlayableItems,
    ApplyToAllItems,
    ChangeAddon,
    ChangeAddonHelp,
    ChangeAddonPrompt,
    AddonAutoDetect,
    AddonAutoDetected,
    AddonMediaListNoAddonForUrl,
    DefaultRemoteStreamAddon,
    DefaultRemoteStreamAddonHelp,
    AddonDetailWait,
    MinimumDetailWait,
    MaximumDetailWait,
    AddonDetailWaitHelp,
    AddonDetailWaitInvalid,
    Addons,
    AddonOverview,
    AddonUpdates,
    AddonSources,
    ManageAddonSources,
    AddonSetupRequired,
    ConfigureAddon,
    ManageAddon,
    AllAddonSources,
    AddonLocalFile,
    AddonDefaults,
    AddonJustChanged,
    AddonUpdateAvailable,
    AddonMoreOptionsFor,
    AddonUpdatesAvailable,
    AddonInstalled,
    AddonInstallTitle,
    AddonUpdateTitle,
    AddonEnableTitle,
    AddonSetupTitle,
    AddonManageTitle,
    AddonInstallComplete,
    AddonLater,
    AddonUpdateHelp,
    AddonEnableHelp,
    AddonSetupHelp,
    AddonReviewAgain,
    AddonNotFound,
    BackToAddons,
    AvailableVersion,
    BrowseAddons,
    CheckForUpdates,
    InstallFromFile,
    InstallRepositoryFromFile,
    License,
    UnknownSources,
    UnknownSourcesHelp,
    Verified,
    Unverified,
    Sideloaded,
    GitCheckout,
    FileZipLabel,
    FileInstallHelp,
    FileReview,
    FileTrustDecision,
    FileRepoReviewHelp,
    FileRepoImported,
    FilePackageInstalled,
    FileAdvancedGit,
    FileGitHelp,
    FileCheckoutFolder,
    FileRescan,
    FileScanned,
    FileRemoveSource,
    FileRemoveHelp,
    FileSourceRemoved,
    FileInvalid,
    FileMissing,
    FileTooLarge,
    FileReviewExpired,
    FileReviewConflict,
    FileUnavailable,
    FileReviewBusy,
    OfficialSource,
    AdoptOfficialSource,
    OfficialSourceAdoptHelp,
    OfficialLastDownloaded,
    OfficialSourceOwnedHelp,
    OfficialSourceRemovalHelp,
    OfficialSourcePending,
    OfficialSourceChanged,
    OfficialSourceConflict,
    OfficialSourceFailed,
    OfficialCatalogBundled,
    OfficialCatalogDownloaded,
    OfficialAutoLabel,
    OfficialAutoHelp,
    OfficialLastAttempt,
    OfficialLastSuccess,
    OfficialNextCheck,
    OfficialChecking,
    OfficialCheckQueued,
    OfficialCheckRequested,
    OfficialCheckFailed,
    OfflineBundle,
    LegacyUnmanaged,
    AdoptAddonSource,
    LegacyAdoptionHelp,
    Enabled,
    Disabled,
    Source,
    ViewSourceCode,
    Version,
    NextVersion,
    NoAddonsMatch,
    AddonsUpToDate,
    AddonRepositories,
    AvailableAddons,
    InstalledAddons,
    AddRepository,
    RepositoryUrl,
    PublicSigningKey,
    DeploymentManagedRepositories,
    LastRefresh,
    NeverRefreshed,
    ChooseFile,
    NoFileSelected,
    EditRepository,
    OfficialRepositoryProtected,
    UnknownSourcesRequired,
    NoRepositories,
    AddonPackage,
    RepositoryPackage,
    NoSigningKeyPinned,
    Refresh,
    Install,
    UpdateAddon,
    Uninstall,
    Configuration,
    SecretReference,
    EnvironmentVariable,
    SecretFile,
    Incompatible,
    PackageUnavailable,
    Official,
    ThirdParty,
    Permissions,
    Capabilities,
    Dependencies,
    Optional,
    MediaReadAccess,
    ExternalCommands,
    ThirdPartyRepositoryWarning,
    AddCustomResolution,
    AddBlock,
    AddBlockGroup,
    AddBlockItem,
    AddBlockToTemplate,
    AddCollection,
    AddContent,
    AddFailed,
    AddFillerPreset,
    AddMultiCollection,
    AddPlaylist,
    AddPlaylistGroup,
    AddPlaylistItem,
    AddRerunCollection,
    AddTemplate,
    AddTemplateGroup,
    AddAddonMediaList,
    AddToCollection,
    AddToEllipsis,
    AddToPlaylist,
    AddToSchedule,
    Actions,
    All,
    AreYouSureDelete,
    Actors,
    AlbumArtist,
    Apply,
    Artist,
    ArtistNotFound,
    AfterDurationEnd,
    AutomaticRefresh,
    AddonDeliveryMode,
    AddonDeliveryStream,
    AddonDeliveryDownloadAhead,
    AddonDeliveryNewVideos,
    AddonDeliveryHelp,
    AddonDeliveryUnavailable,
    AddonSelectionInitialReview,
    AddonSelectionInitialReviewHelp,
    AddonSelectionReviewRequired,
    AddonSelectionEvaluatedAt,
    AddonSelection,
    AddonSelectionHelp,
    AddonSelectionEnabled,
    AddonSelectionPause,
    AddonSelectionAge,
    AddonSelectionNewest,
    AddonSelectionMinimum,
    AddonSelectionMaximum,
    AddonSelectionInclude,
    AddonSelectionExclude,
    AddonSelectionActive,
    AddonSelectionArchived,
    AddonSelectionPreviewHelp,
    AddonSelectionManual,
    AddonSelectionBatch,
    AddonSelectionBatchHelp,
    AddonSelectionBatchInvalid,
    AddonSelectionPinned,
    AddonSelectionExcluded,
    AddonSelectionAutomatic,
    AddonSelectionCutoff,
    AddonSelectionMissingDate,
    AddonSelectionFutureDate,
    AddonSelectionTooOld,
    AddonSelectionMissingDuration,
    AddonSelectionTooShort,
    AddonSelectionTooLong,
    AddonSelectionTitleNotIncluded,
    AddonSelectionTitleExcluded,
    AddonSelectionNewestLimit,
    AddonSelectionInvalid,
    AddonDeliveryCutoff,
    AddonDeliveryFreshCutoff,
    AdaptiveRefreshUnavailable,
    RefreshPublicationPolicy,
    RefreshPublicationReview,
    RefreshPublicationAutomatic,
    RefreshPublicationPolicyHelp,
    AutoPublicationHeld,
    PreparationProcessRecoveryRequired,
    PreparationWorkerUnavailable,
    AutoPublicationBaselineUnavailable,
    AutoPublicationExistingChanges,
    AutoPublicationConflicts,
    AutoPublicationRemovals,
    AutoPublicationRestricted,
    AutoPublicationUnavailable,
    AutoPublicationOptionsChanged,
    AutoPublicationPreparationFailed,
    AutoPublicationConcurrentChange,
    RefreshCadenceAdaptive,
    RefreshCadenceDaily,
    RefreshCadenceWeekly,
    RefreshCadenceMonthly,
    RefreshCadenceYearly,
    RefreshCadenceNever,
    LastSuccessfulRefresh,
    NextScheduledRefresh,
    RefreshRetryAt,
    Balanced,
    Back,
    BackToSettings,
    BackToArtists,
    BackToCollections,
    BackToMovies,
    BackToOtherVideos,
    BackToTvShows,
    BeforeDurationEnd,
    BackToTemplates,
    Badge,
    Block,
    BlockGroup,
    BlockCannotBeMoved,
    BlockCopied,
    BlockCreated,
    BlockDeleted,
    BlockGroupCreated,
    BlockGroupDeleted,
    BlockGroupName,
    BlockGroups,
    BlockItem,
    BlockItems,
    BlockName,
    BlockNotFound,
    BlockPreviewFailed,
    Blocks,
    SmartShuffleAfterDurationMinutes,
    SmartShuffleAfterItems,
    SmartShuffleFilterRules,
    SmartShuffleIncludeFiller,
    SmartShuffleInheritedBlock,
    SmartShuffleInactive,
    SmartShuffleOverrideBlock,
    SmartShufflePreset,
    SharedSpacingPresets,
    SharedSpacingHelp,
    SmartShuffleScope,
    SmartShuffleScopeContentSource,
    SmartShuffleScopePlayout,
    SmartShuffleScopeScheduleItem,
    SmartShuffleValidation,
    ContentParent,
    BlockToRemove,
    BlockWillNotFit,
    Bitrate,
    Cancel,
    Clear,
    Available,
    UnknownAvailability,
    LocalReplacement,
    NoReplacement,
    InvalidReplacement,
    Channels,
    ChannelsDescription,
    Close,
    Collections,
    CollectionDeleted,
    CollectionSaved,
    SaveCollection,
    ComponentGallery,
    ComputingPreview,
    Confirm,
    ConfirmDelete,
    CommentaryTracks,
    Content,
    ContentVariantAcoustic,
    ContentVariantAlternateVersion,
    ContentVariantBehindTheScenes,
    ContentVariantDeletedScene,
    ContentVariantDirectorsCut,
    ContentVariantExtended,
    ContentVariantExtra,
    ContentVariantFeaturette,
    ContentVariantInterview,
    ContentVariantLive,
    ContentVariantOfficialVideo,
    ContentVariantOther,
    ContentVariantRemaster,
    ContentVariantRemix,
    ContentVariantScene,
    ContentVariantSearchHelp,
    ContentVariantShort,
    ContentVariantSpecialFeatures,
    ContentVariantTrailer,
    ContentVariantUnplugged,
    ContentVariantVersions,
    ContentRatings,
    CustomResolutionHeight,
    CustomResolutionWidth,
    CustomResolutions,
    Dark,
    DaysToBuild,
    AddBreakContent,
    AddDeco,
    AddDecoGroup,
    AddDecoTemplate,
    AddDecoTemplateGroup,
    AtChapterMarkers,
    BackToDecos,
    BackToDecoTemplates,
    BetweenBlockItems,
    BlockFinish,
    BlockStart,
    BreakContent,
    BreakContentBody,
    BreakContentItem,
    BreakContentMode,
    DeadAirFallback,
    DeadAirFallbackBody,
    DeadAirFallbackCollectionType,
    DeadAirFallbackMode,
    Deco,
    DecoCannotBeAdded,
    DecoCannotBeMoved,
    DecoCreated,
    DecoDeleted,
    DecoGroup,
    DecoGroupCreated,
    DecoGroupDeleted,
    DecoGroupName,
    DecoGroups,
    DecoName,
    DecoNotFound,
    DecoSaved,
    Decos,
    DecoTemplate,
    DecoTemplateCreated,
    DecoTemplateDeleted,
    DecoTemplateGroup,
    DecoTemplateGroupCreated,
    DecoTemplateGroupDeleted,
    DecoTemplateGroupName,
    DecoTemplateGroups,
    DecoTemplateName,
    DecoTemplateNotFound,
    DecoTemplateSaved,
    AddDecoToTemplate,
    DecoToRemove,
    DecoTemplates,
    DefaultFiller,
    DefaultFillerBody,
    DefaultFillerCollectionType,
    DefaultFillerMode,
    DefaultFfmpegProfile,
    DefaultFfmpegProfileHelp,
    DefaultMinimumLogLevel,
    DefaultMpegTsScript,
    DefaultMpegTsScriptHelp,
    BuiltInMpegTsWrapper,
    Decorations,
    Debug,
    Delete,
    DeleteAll,
    DeleteBlock,
    DeleteBlockGroup,
    DeleteCustomResolution,
    DeleteCollection,
    DeleteDeco,
    DeleteDecoGroup,
    DeleteDecoTemplate,
    DeleteDecoTemplateGroup,
    DeleteFillerPreset,
    DeleteMultiCollection,
    DeletePlaylist,
    DeletePlaylistGroup,
    DeleteRerunCollection,
    DeleteTemplate,
    DeleteTemplateGroup,
    DeleteAddonMediaList,
    Disable,
    DisabledCollectionsAlreadyPresent,
    EmptyTrash,
    ExtractEmbeddedSubtitles,
    ErasedPlayoutItemsAndHistory,
    EraseFailed,
    EraseItemsAndHistory,
    ErasePlayoutItemsAndHistoryConfirm,
    Episode,
    FanArt,
    Failed,
    Ffmpeg,
    FileNotFound,
    Finish,
    Fatal,
    FfmpegPath,
    FfmpegPathHelp,
    FfmpegProfiles,
    FfprobePath,
    FfprobePathHelp,
    FillerPreset,
    FillerPresetActionFailed,
    FillerPresetCouldNotBeSaved,
    FillerPresetDeleted,
    FillerPresetExpressionHelp,
    FillerPresetSaved,
    FillerPresets,
    Flags,
    GraphicsElementsMode,
    GlobalFallbackFiller,
    GlobalWatermark,
    LocalLibraryNotFound,
    NewLocalLibrary,
    NewChannel,
    HealthDatabaseMigration,
    HealthDatabaseMigrationChecksum,
    HealthDowngrade,
    HealthDynamicText,
    HealthEmptySchedule,
    HealthEpisodeMetadata,
    HealthFfmpegCapabilities,
    HealthFfmpegReports,
    HealthFfmpegVersion,
    HealthHardwareGraph,
    HealthJukeboxRequests,
    HealthLocalTv,
    HealthMirrorChannels,
    HealthMovieMetadata,
    HealthPinnedStreams,
    HealthProviderConnectivity,
    HealthRemoteAddonReadiness,
    HealthRemoteScheduleCompatibility,
    HealthSearchProjection,
    HealthSourceOrientation,
    HealthSqliteDefaults,
    HealthTsduck,
    HealthVaapiDevice,
    HealthZeroDuration,
    HealthSqliteDefaultsOk,
    HealthSearchProjectionOk,
    TroubleshootingSettingsFor,
    TeletextDiagnosticCandidate,
    TeletextDiagnosticInvocation,
    TeletextOpenPage,
    GoHome,
    HdHomeRun,
    HealthChecks,
    Height,
    Information,
    HlsDirectOutputFormat,
    HlsSegmenterIdleTimeout,
    HlsSegmenterIdleTimeoutHelp,
    HlsSegmenterInitialSegmentCount,
    HlsSegmenterInitialSegmentCountHelp,
    SetupTitle,
    SetupWelcome,
    SetupResume,
    SetupReturn,
    SetupInstallation,
    SetupConfigure,
    SetupNew,
    SetupNewHint,
    SetupFolder,
    SetupRemote,
    SetupRemoteHint,
    SetupImport,
    SetupImportHint,
    SetupImportHelp,
    SetupRestore,
    SetupRestoreHint,
    SetupStop,
    SetupCopy,
    SetupRestart,
    SetupLoadFailed,
    SetupBegin,
    SetupSkip,
    SetupScan,
    SetupChanged,
    SetupInvalid,
    SetupScanFailed,
    SetupSaveFailed,
    SetupOpen,
    SetupProfile,
    SetupProfileDefault,
    SetupProfileCustom,
    SetupProfilePortable,
    SetupProfileCheck,
    SetupProfileFound,
    SetupProfileEmpty,
    SetupProfileFixed,
    SetupProfileUse,
    SetupProfileCreate,
    SetupProfileReplace,
    SetupProfileConfirm,
    SetupProfileRestart,
    SetupProfilePending,
    SetupProfileInvalid,
    SetupProfileChanged,
    SetupProfileUnavailable,
    SetupProviderScript,
    SetupFinish,
    HomeRunning,
    ReleaseNotes,
    FullChangelog,
    HttpMinimumLogLevel,
    Id,
    Images,
    ImageFolderDurations,
    ImageDurationHelp,
    ImageDurationSaved,
    Item,
    ItemActions,
    ItemType,
    Items,
    Language,
    Languages,
    MusicLabels,
    LeaveEmptyToAutoDetect,
    Libraries,
    LibraryRefreshInterval,
    Light,
    Lists,
    Loading,
    LoadingMembers,
    Local,
    Logging,
    LogRotation,
    LogEventsPerFile,
    LogEventsPerFileHelp,
    LogRetainedFiles,
    LogRetainedFilesHelp,
    InvalidLogRotationLimits,
    M3u,
    Media,
    MediaInfo,
    MediaSources,
    MpegTsTroubleshooting,
    Movie,
    MovieNotFound,
    Movies,
    MusicVideo,
    MultiCollections,
    ManualCollections,
    MatchFailed,
    MatchStatus,
    MatchAddonMediaListItems,
    Members,
    Merge,
    Music,
    Name,
    NameRequired,
    Networks,
    NewCollection,
    NewCollectionTitle,
    NewFillerPreset,
    NewMultiCollection,
    NewTemplateGroup,
    NewTemplateName,
    NextPage,
    Next24Hours,
    NoFillerPresets,
    NoBlockItems,
    NoItems,
    NoItemsToDisplay,
    No,
    NoCollections,
    NoDecosFound,
    NoDecoTemplatesFound,
    NoMembers,
    NoMultiCollections,
    NoRerunCollections,
    NoRerunCollectionsHelp,
    EmptyListTitle,
    EmptyListHelp,
    DateNotation,
    TimeNotation,
    FollowLanguage,
    DateNotationDmy,
    DateNotationMdy,
    DateNotationYmd,
    TimeNotation24h,
    TimeNotation12h,
    DateTimeNotationHelp,
    NoTemplatesFound,
    NotFound,
    OtherVideo,
    OtherVideoNotFound,
    OtherVideos,
    OpenBrowser,
    Playout,
    PlayoutItemsAndHistory,
    PlayoutNotFound,
    Playouts,
    PlayAll,
    Playlist,
    PlaylistAdded,
    PlaylistDeleted,
    PlaylistGroup,
    PlaylistGroupAdded,
    PlaylistGroupDeleted,
    PlaylistGroupName,
    PlaylistGroups,
    PlaylistItem,
    PlaylistItems,
    PlaylistName,
    PlaylistNotFound,
    PlaylistPlayoutPreview,
    PlaylistPreviewEmpty,
    Playlists,
    ProbeForInterlacedFrames,
    PreferredAudioLanguage,
    DefaultSubtitleLanguage,
    FallbackSubtitleLanguage,
    OriginalLanguageOption,
    UndefinedLanguageOption,
    Previous24Hours,
    PreviousPage,
    RerunCollections,
    RerunCollection,
    RerunCollectionActionFailed,
    RerunCollectionDeleted,
    RerunCollectionNameRequired,
    RerunCollectionSaved,
    RerunPlaybackOrder,
    RemoteStreams,
    RemoteStream,
    PublishedOptions,
    PlaybackHealth,
    Configure,
    Watch,
    RemoteStreamPlaylists,
    PlaylistUrl,
    Extractor,
    DestinationFolder,
    SyncInterval,
    MaxItems,
    RemovedEntries,
    CreateOrderedPlaylist,
    SyncNow,
    LastSync,
    NeverSynced,
    ManagedManifestReadOnly,
    Truncated,
    MissingDuration,
    Orphaned,
    Materialized,
    State,
    Upstream,
    NewestFirst,
    Keep,
    ResetChannels,
    RemoveBreakContent,
    RemoveDecoFromTemplate,
    RowsPerPage,
    SaveSettings,
    Save,
    SaveMultiCollection,
    SavePlaylist,
    SaveTroubleshootingReportsToDisk,
    SaveAsSmartCollection,
    SearchQueryRequired,
    Scanner,
    ScanningMinimumLogLevel,
    Scheduling,
    SchedulingMinimumLogLevel,
    StartWithWindows,
    StartWithWindowsHelp,
    Schedules,
    AddSchedule,
    AddScheduleItem,
    AddSmartCollection,
    Album,
    Chronological,
    CollectionSize,
    CollectionType,
    Count,
    CopySchedule,
    CopyScheduleItem,
    CustomTitle,
    DeleteSchedule,
    DeleteScheduleItem,
    DeleteSmartCollection,
    DetailRowsPerPage,
    Director,
    Directors,
    DiscardToFillAttempts,
    Duration,
    Dynamic,
    EditProperties,
    EditScheduleItems,
    EditSmartCollection,
    EnterNameForNewSchedule,
    Fixed,
    FixedStartTimeBehavior,
    Flood,
    Flexible,
    FlexibleStartSoonAsPossible,
    FlexibleStartSoonAsPossibleAfterStartTime,
    FillWithGroupMode,
    GraphicsElements,
    AddGraphicsElement,
    DrawtextRendererOption,
    DrawtextSettings,
    GraphicsMetadataRefreshSeconds,
    GraphicsMetadataRefreshHelp,
    GraphicsMetadataRefreshBounds,
    ProgrammeTemplateHelp,
    GraphicsItemVariables,
    GraphicsItemVariablesHelp,
    GraphicsContextPreview,
    GraphicsContextPreviewHelp,
    GraphicsPreviewTimeHelp,
    GraphicsPreviewSavedHelp,
    GraphicsPreviewAmbiguous,
    GraphicsItemVariablesInvalid,

    DrawvgRendererOption,
    EditGraphicsElement,
    FontFile,
    FontFileOptionalHelp,
    GraphicsElement,
    GraphicsElementConfigInvalid,
    GraphicsElementKindImage,
    GraphicsElementKindMotion,
    GraphicsElementKindScript,
    GraphicsElementKindSubtitle,
    GraphicsElementKindText,
    GraphicsElementNameTooLong,
    GraphicsElementNotEditable,
    GraphicsElementNotFound,
    GraphicsElementNotText,
    GraphicsElementSaved,
    GraphicsElementSaveFailed,
    GraphicsElementType,
    GraphicsExistingDrawvgHelp,
    GraphicsStreamRestartHelp,
    NoGraphicsElements,
    RefreshPeriodBounds,
    RefreshPeriodMilliseconds,
    ReloadFrameInterval,
    ReloadFrameIntervalBounds,
    Renderer,
    SaveGraphicsElement,
    TextTemplate,
    TextTemplateRequired,
    TextTemplateTooLong,
    GraphicsIds,
    Genres,
    GroupName,
    GroupMultiPartEpisodesHelp,
    GuideMode,
    KeepMultiPartEpisodesTogether,
    Marathon,
    MarathonBatchSize,
    MarathonBatchSizeHelp,
    MarathonGroupBy,
    MarathonShuffleGroups,
    MarathonShuffleItems,
    MidRollFiller,
    MidRoll,
    MoveDown,
    MoveUp,
    ReorderPlaylistItem,
    MultiCollection,
    MultiCollectionDeleted,
    MultiCollectionItems,
    MultiCollectionNameRequired,
    MultiCollectionNameTooLong,
    MultiCollectionSaved,
    MultiEpisodeGroupSize,
    MultiEpisodeShuffle,
    Multiple,
    MultipleCount,
    MultipleCountHelp,
    MultipleMode,
    NewScheduleName,
    NewSmartCollection,
    NoScheduleItems,
    NoSchedules,
    Normal,
    Offline,
    One,
    OrderedGroups,
    Playback,
    PlaybackOrder,
    PlaybackOrderUpdateFailed,
    PlaybackOrderUpdated,
    PlaylistItemSize,
    PlayoutDurationHours,
    PlayoutDurationMinutes,
    PostRollFiller,
    PostRoll,
    PreRollFiller,
    PreRoll,
    Random,
    RandomCount,
    RandomRotation,
    RemainingDurationHelp,
    RandomStartPoint,
    RemoveFailed,
    RemovedFromCollection,
    RemoveFromCollection,
    Rename,
    RenameFailed,
    ReorderFailed,
    RerunFirstRun,
    RerunRerun,
    ReadOnlyTwentyFourHourPlayoutView,
    SaveSchedule,
    SaveScheduleItems,
    ScheduleSaveDeferred,
    ScheduleSaveAndRefresh,
    ScheduleDeferredHelp,
    ScheduleDeferredPending,
    ScheduleDeferredApplied,
    ScheduleDeferredBoundary,
    ScheduleDeferredLastBuild,
    ScheduleDeferredBuildSucceeded,
    ScheduleDeferredSaved,
    ScheduleDeferredIncompatible,
    ScheduleDeferredBusy,
    ScheduleDeferredInvalidTimeline,
    SaveSmartCollection,
    Schedule,
    ScheduleActionFailed,
    ScheduleAsGroup,
    ScheduleKind,
    ScheduleKindBlock,
    ScheduleKindClassic,
    ScheduleKindExternalJson,
    ScheduleKindScripted,
    ScheduleKindSequential,
    SchedulingContext,
    ScheduleItem,
    ScheduleItemActionFailed,
    ScheduleItemFiller,
    ScheduleItemFillerHelp,
    ScheduleItemOverrides,
    ScheduleItems,
    ScheduleNotFound,
    ScheduleSaveFailed,
    SearchForDecos,
    SearchForDecoTemplates,
    SearchForSchedules,
    SearchForManualCollections,
    SearchForRerunCollections,
    SearchForSmartCollections,
    SearchForTemplates,
    SearchForBlocks,
    SearchForMultiCollections,
    SearchQuery,
    BlockSearchQueryPlaceholder,
    SearchTitle,
    SearchTitleDisplay,
    SearchSmartCollection,
    Season,
    SeasonEpisode,
    Unnumbered,
    SeasonNotFound,
    Select,
    SelectCollection,
    SelectAll,
    SelectGroupForNewTemplate,
    SelectScheduleItemPrompt,
    SelectSchedule,
    SelectSmartCollection,
    Shuffle,
    ShuffleInOrder,
    ShuffleScheduleItems,
    ShuffleScheduleItemsHelp,
    ShuffledGroups,
    Show,
    SimilarityRules,
    SmartShuffle,
    ShowNotFound,
    Shows,
    Start,
    StartTime,
    StartTimeOnOrAfter,
    StartType,
    Strict,
    StrictAlwaysWaitExactStartTime,
    StrictWaitExactStartTime,
    SavedDecos,
    SavedDecoTemplates,
    TailFiller,
    TailMode,
    Tail,
    TelevisionSeason,
    TelevisionShow,
    TreatCollectionsAsShows,
    TreatCollectionsAsShowsHelp,
    Type,
    TypeToSearch,
    Search,
    Filters,
    ActiveFilters,
    ClearFilters,
    CreateSmartCollection,
    FromYear,
    ToYear,
    CollectionComposer,
    CollectionDetails,
    Rules,
    Overview,
    MatchAll,
    MatchAllHelp,
    MatchAny,
    MatchAnyHelp,
    ExcludeAny,
    ExcludeAnyHelp,
    AddRule,
    EditRule,
    RemoveRule,
    RuleField,
    Genre,
    Studio,
    Network,
    Actor,
    Writer,
    SubtitleLanguage,
    ShowTitle,
    ContentKindLabel,
    SubKindLabel,
    HasCommentary,
    AllFields,
    MatchType,
    MatchValue,
    TextContains,
    ExactPhrase,
    Wildcard,
    Fuzzy,
    Range,
    RangeStart,
    RangeEnd,
    NestedGroup,
    NestedGroupHelp,
    AddNestedGroup,
    EditNestedGroup,
    BackToRules,
    BackToSearch,
    CanonicalQuery,
    CanonicalQueryHelp,
    LivePreview,
    MatchingItems,
    QueryValid,
    QueryInvalid,
    SearchRuleValueRequired,
    SearchGroupRequired,
    SearchWildcardRequired,
    SavedSearches,
    SavedSearchName,
    SavedSearchHelp,
    ChooseSavedSearch,
    LoadSavedSearch,
    SaveSavedSearch,
    UpdateSavedSearch,
    NewSavedSearch,
    DeleteSavedSearch,
    SavedSearchSaved,
    SavedSearchDeleted,
    SavedSearchLoaded,
    SavedSearchNameRequired,
    SavedSearchNameTooLong,
    SavedSearchNameUnique,
    NoSavedSearches,
    RefreshPreview,
    NoRules,
    SearchFiltersHelp,
    SearchMedia,
    SearchMoviesOrShows,
    SearchAddonMediaList,
    SearchingMinimumLogLevel,
    Settings,
    SettingsSaveFailed,
    ShowMediaInfo,
    ScriptedScheduleTimeout,
    SkipMissingItems,
    SkipMissingItemsHelp,
    SmartCollections,
    SmartCollection,
    SmartCollectionDeleted,
    SmartCollectionQueryPlaceholder,
    SmartCollectionSaved,
    SaveAddonMediaList,
    Songs,
    SplitTimeEvenly,
    StreamingMinimumLogLevel,
    Studios,
    Support,
    Template,
    TemplateCopied,
    TemplateCreated,
    TemplateDeleted,
    TemplateGroup,
    TemplateGroupCreated,
    TemplateGroupDeleted,
    TemplateGroupName,
    TemplateGroups,
    TemplateName,
    TemplateNotFound,
    Templates,
    Theme,
    ThisActionCannotBeUndone,
    ThisCollectionHasNoItemsYet,
    Thumbnail,
    Title,
    ToggleNavigation,
    TotalDurationHelp,
    TotalPointsHelp,
    TotalProgressHelp,
    AddonMediaList,
    AddonMediaListActionFailed,
    AddonMediaListAdded,
    AddonMediaListDeleted,
    AddonMediaListMatched,
    AddonMediaListNotFound,
    AddonMediaListSaveFailed,
    AddonMediaListSaved,
    AddonMediaLists,
    AddonToolMaintenance,
    AddonToolMaintenanceNone,
    AddonToolUpdatePermission,
    AddonToolMaintenanceQueued,
    AddonToolMaintenanceRunning,
    AddonToolMaintenanceWaiting,
    AddonToolUpdated,
    AddonToolAlreadyCurrent,
    AddonToolManualUpdate,
    AddonToolManualHelp,
    AddonToolFailedHelp,
    AddonToolUpdateFailedStale,
    AddonToolUpdateVersions,
    AddonToolVersionHelp,
    AddonToolUnavailableHelp,
    AddonToolBusyHelp,
    AddonToolCleanupHelp,
    AddonListDiskWarnings,
    AddonListDiskWarningGb,
    AddonListsCombinedDiskWarningGb,
    AddonListDiskWarningHelp,
    AddonListDiskWarningFailed,
    PlaybackDataAccessTitle,
    LegacyMpegTsCapacityBrief,
    LegacyMpegTsCapacityHelp,
    ScanWorkerTitle,
    ScanWorkerUnavailableBrief,
    ScanWorkerUnavailableHelp,
    TeletextDecoderTitle,
    TeletextBroadcastCheck,
    TeletextStatusNotLive,
    TeletextStatusLive,
    TeletextStatusPublished,
    TeletextStatusUnpublished,
    TeletextStatusNoSource,
    TeletextStatusRouteBlocked,
    TeletextStatusFailed,
    TeletextStatusNotPublished,
    TeletextStatusPendingDetail,
    TeletextStatusLiveDetail,
    TeletextStatusPublishedIdle,
    TeletextPageSetTitle,
    TeletextPageSetHelp,
    TeletextPageSetEmpty,
    TeletextPageSetEmptyHelp,
    TeletextPageSetPages,
    TeletextPageSetSource,
    TeletextPageSetStatus,
    TeletextPageSetAddon,
    TeletextPageSetRangeUnknown,
    TeletextPageSetStart,
    TeletextSourceOn,
    TeletextSourceOff,
    TeletextSourceDisabled,
    TeletextSourceMissing,
    TeletextSourceNeedsAttention,
    TeletextSourceHelp,
    TeletextSourceUnavailableHelp,
    TeletextSourceFixAddon,
    TeletextSourceEnable,
    TeletextSourceEnableHelp,
    TeletextSourceSettings,
    TeletextGuideSetup,
    TeletextGuideRepair,
    TeletextGuideRepairHelp,
    TeletextGuidePreviewAction,
    TeletextGuidePublish,
    TeletextGuidePublished,
    TeletextGuideAdvanced,
    TeletextSourceAdvanced,
    TeletextSettingSource,
    TeletextSettingDefault,
    TeletextSettingCustom,
    TeletextGuideSourceTitle,
    TeletextGuideSourceHelp,
    TeletextGuideSourceSummary,
    TeletextGuideSourceNone,
    TeletextCustomPagesTitle,
    TeletextCustomPagesNone,
    TeletextCustomPagesHelp,
    TeletextCustomPagesEmpty,
    TeletextPublishTitle,
    TeletextPublishHelp,
    TeletextPublishAdvanced,
    TeletextStepCheck,
    TeletextStepPreview,
    TeletextStepPublish,
    TeletextCheckTechnical,
    TeletextCheckTechnicalHelp,
    TeletextScriptNotice,
    TeletextChannelTitle,
    TeletextChannelBaseHelp,
    TeletextChannelEmpty,
    TeletextChannelProfiles,
    TeletextProfileCreate,
    TeletextProfileSave,
    TeletextProfileName,
    TeletextProfileSharedHelp,
    TeletextBindingProfile,
    TeletextBindingSave,
    TeletextBindingOff,
    TeletextBindingNone,
    TeletextProfileInheritHelp,
    TeletextProfileOverride,
    TeletextProfileValue,
    TeletextProfileReference,
    TeletextProfileConfigured,
    TeletextProfileMissingInstallation,
    TeletextProfileDisabledInstallation,
    TeletextProfileIncompatibleInstallation,
    TeletextProfileInvalidSettings,
    TeletextProfileDeleted,
    TeletextProfileStaleInstallation,
    TeletextAdminConflict,
    TeletextAdminInvalid,
    TeletextAdminUnavailable,
    TeletextAdminSaved,
    TeletextAdminWrongAddon,
    TeletextAdminLimit,
    TeletextProfileRedacted,
    TeletextProfileRepairHelp,
    TeletextAuthoringTitle,
    TeletextEffectiveAuthoringTitle,
    TeletextEffectiveAuthoringHelp,
    TeletextEffectiveAuthoringUnavailable,
    TeletextEffectiveAuthoringAbsent,
    TeletextEffectiveScopeExpiry,
    TeletextPreviewAbsent,
    TeletextEffectiveEditorUnavailable,

    TeletextAuthoringHelp,
    TeletextAuthoringStaticHelp,
    TeletextGuideChannels,
    TeletextGuideChannelsHelp,
    TeletextGuideChannelsUnavailable,
    TeletextAuthoringUnavailable,
    TeletextDesignName,
    TeletextEntryProducer,
    TeletextEntryPage,
    TeletextEntrySubpage,
    TeletextV1Region,
    TeletextV1WesternLatin,
    TeletextResourceLifecycle,
    TeletextResourceLifecycleHelp,
    TeletextValidateSaveDraft,
    TeletextDraftSaved,
    TeletextEditorTitle,
    TeletextEditorHelp,
    TeletextEditorOwnershipHelp,
    TeletextEditorTemplateHelp,
    TeletextEditorImportHelp,
    TeletextEditorNoPublicationHelp,
    TeletextEditorUnavailable,
    TeletextEditorExportPage,
    TeletextEditorExportSet,
    TeletextEditorSidecar,
    TeletextEditorFiles,
    TeletextEditorImport,
    TeletextObjectCopyTitle,
    TeletextObjectCopyHelp,
    TeletextObjectCopySource,
    TeletextObjectCopyNumber,
    TeletextObjectCopyAction,
    TeletextObjectCopyCurrentHelp,
    TeletextObjectCopyInvalid,
    TeletextSecondaryDefaultTitle,
    TeletextSecondaryDefaultHelp,
    TeletextSecondaryDefaultChoice,
    TeletextSecondaryDefaultOriginal,
    TeletextSecondaryDefaultNone,
    TeletextSecondaryDefaultDesignated,
    TeletextSecondaryDefaultCode,
    TeletextSecondaryDefaultSave,
    TeletextSecondaryDefaultCurrentHelp,
    TeletextSecondaryDefaultInvalid,
    TeletextObjectRemoveTitle,
    TeletextObjectRemoveHelp,
    TeletextObjectRemoveTarget,
    TeletextObjectRemoveAction,
    TeletextObjectRemoveCurrentHelp,
    TeletextObjectRemoveInvalid,
    TeletextObjectAddTitle,
    TeletextObjectAddHelp,
    TeletextObjectAddResource,
    TeletextObjectAddType,
    TeletextObjectAddAction,
    TeletextObjectAddInvalid,
    TeletextObjectAddCurrentHelp,
    TeletextResourceBankTitle,
    TeletextResourceBankHelp,
    TeletextResourceDisplay,
    TeletextResourceBankKind,
    TeletextResourceBankPage,
    TeletextResourceBankSubpage,
    TeletextResourceBankCounter,
    TeletextResourceBankUpdate,
    TeletextResourceBankUnchanged,
    TeletextResourceBankChanged,
    TeletextResourceBankLastSubpage,
    TeletextResourceBankMoreSubpages,
    TeletextResourceBankFinalSubpage,
    TeletextResourceBankAction,
    TeletextResourceBankInvalid,
    TeletextSubpageAnnouncementTitle,
    TeletextSubpageAnnouncementHelp,
    TeletextSubpageAnnouncementDisplays,
    TeletextSubpageAnnouncementAction,
    TeletextSubpageAnnouncementInvalid,
    TeletextObjectAttachmentTitle,
    TeletextObjectAttachmentHelp,
    TeletextObjectAttachmentAction,
    TeletextObjectAttachmentRestoreTitle,
    TeletextObjectAttachmentRestoreHelp,
    TeletextObjectAttachmentRestoreAction,
    TeletextObjectSelectionTitle,
    TeletextObjectSelectionHelp,
    TeletextObjectSelectionPageTarget,
    TeletextObjectSelectionMask,
    TeletextObjectSelectionMaskHelp,
    TeletextObjectSelectionCalls,
    TeletextObjectSelectionMainCalls,
    TeletextObjectSelectionCaller,
    TeletextObjectSelectionCommand,
    TeletextObjectSelectionCurrentTarget,
    TeletextObjectSelectionOffset,
    TeletextObjectSelectionNoOffset,
    TeletextObjectSelectionCallTarget,
    TeletextObjectSelectionAction,
    TeletextObjectSelectionInvalid,
    TeletextResourceEditCurrentHelp,
    TeletextObjectTypeActive,
    TeletextObjectTypeAdaptive,
    TeletextObjectTypePassive,
    TeletextEditorLimit,
    TeletextEditorMismatch,
    TeletextEditorProtected,
    TeletextEditorNoChanges,
    TeletextEditorSyntax,
    TeletextEditorMissingReceipt,
    TeletextDeliveryTitle,
    TeletextDeliveryHelp,
    TeletextDeliveryUnavailable,
    TeletextDeliveryEmpty,
    TeletextDeliveryIncomplete,
    TeletextDeliveryLabel,
    TeletextDeliveryRequested,
    TeletextDeliveryConfirmed,
    TeletextDeliveryWaiting,
    TeletextDeliveryApplied,
    TeletextDeliveryRejected,
    TeletextDeliveryUnconfirmed,
    TeletextDeliveryAbsent,
    TeletextDeliveryGeneration,
    TeletextFieldRevision,
    TeletextFieldReady,
    TeletextFieldFailed,
    TeletextFieldLastFailure,
    TeletextFieldHealthTitle,
    TeletextFieldHealthBrief,
    TeletextFieldHealthHelp,

    TeletextGuideRuntimeSnapshot,
    TeletextGuideInitialSeed,
    TeletextGuideFresh,
    TeletextGuideStaticOnly,
    TeletextGuideFull,
    TeletextGuideNoPages,
    TeletextGuideUnavailable,
    TeletextGuideLastSuccess,
    TeletextGuideLastFailure,
    TeletextGuideNext,
    TeletextGuideRetry,
    TeletextGuideSource,
    TeletextGuidePreparation,
    TeletextGuideReview,
    TeletextGuideReadLimit,
    TeletextGuideRecheck,
    TeletextGuideQueued,
    TeletextGuideRevoked,
    TeletextGuideOverdue,
    TeletextGuideStale,
    TeletextGuideCapturedAt,
    TeletextGuideCurrentPreview,
    TeletextGuideCurrentPreviewHelp,
    TeletextGuideMaintenanceTitle,
    TeletextGuideMaintenanceDisabled,
    TeletextGuideMaintenanceEmpty,
    TeletextGuideMaintenanceSummary,
    TeletextGuideMaintenanceUnavailable,
    TeletextGuideAttentionChannels,
    TeletextGuidePreviewUnavailable,
    TeletextGuideMissingAuthorization,
    TeletextPublicationTitle,
    TeletextPublicationHelp,
    TeletextPublicationUnrequested,
    TeletextPublicationPending,
    TeletextPublicationSelected,
    TeletextPublicationUnavailable,
    TeletextPublicationRequest,
    TeletextPublicationPublish,
    TeletextPublicationConflict,
    TeletextPublicationRequestSaved,
    TeletextPublicationSelectedSaved,
    TeletextPublicationReplacePending,
    TeletextPreviewTitle,
    TeletextPreviewHelp,
    AtlasIndex,
    AtlasSave,
    AtlasSettings,
    AtlasColours,
    AtlasWhite,
    AtlasMagenta,
    AtlasBlue,
    AtlasNoLink,
    AtlasReveal,
    AtlasHide,
    AtlasCycle,
    AtlasPause,
    AtlasAddPages,
    AtlasTemplate,
    AtlasSection,
    AtlasDraft,
    AtlasPeriod,
    AtlasPlay,
    AtlasPublished,
    AtlasAdvanced,
    AtlasGuideIndex,
    AtlasGuidePage,
    AtlasBanner,
    AtlasBannerColour,
    AtlasHeadingColour,
    AtlasTheme,
    AtlasSubpages,
    AtlasNone,
    AtlasNoPreview,
    AtlasUnsaved,
    AtlasText,
    AtlasChannelSource,
    AtlasFrom,
    AtlasClear,
    AtlasAuto,
    TeletextPreviewPage,
    TeletextPreviewSubpage,
    TeletextPreviewLoad,
    TeletextPreviewDiagnostics,
    TeletextPreviewNoDiagnostics,
    TeletextPreviewReceiverHeader,
    TeletextPreviewVideo,
    TeletextPreviewUnresolved,
    TeletextDraftMissing,
    TeletextLayoutLimit,
    TeletextPageEncodingFailed,
    TeletextWorkBusy,
    TeletextWorkExpired,
    TeletextAuthoringRejected,
    TeletextPreviewPosition,
    TeletextPreviewSource,
    TeletextPreviewReload,
    TeletextPreviewEditorialTitle,
    TeletextPreviewEditorialHelp,
    TeletextPreviewRegion,
    TeletextPreviewArea,
    TeletextPreviewExtent,
    TeletextPreviewPermission,
    TeletextPreviewFree,
    TeletextPreviewZone,
    TeletextPreviewGenerated,
    TeletextPreviewDynamicField,
    TeletextPreviewBinding,
    TeletextPreviewNoEditorialMetadata,
    TeletextPreviewPanelLeft,
    TeletextPreviewPanelMain,
    TeletextPreviewPanelRight,
    TeletextNavIndex,
    TeletextNavRed,
    TeletextNavGreen,
    TeletextNavYellow,
    TeletextNavCyan,
    TeletextAuthoringHealthTitle,
    TeletextAuthoringHealthAbsentBrief,
    TeletextAuthoringHealthAbsentDetail,
    TeletextAuthoringHealthValidBrief,
    TeletextAuthoringHealthValidDetail,
    TeletextAuthoringHealthInvalidBrief,
    TeletextAuthoringHealthInvalidDetail,
    TeletextAuthoringHealthUnreadableBrief,
    TeletextAuthoringHealthUnreadableDetail,
    TeletextWorkTitle,
    TeletextWorkDefault,
    TeletextWorkConfigured,
    TeletextWorkInvalid,
    TeletextSourceStorageInvalid,
    TeletextOutputTitle,
    TeletextOutputAbsentBrief,
    TeletextOutputAbsentHelp,
    TeletextOutputConfiguredBrief,
    TeletextOutputConfiguredHelp,
    TeletextOutputInvalidBrief,
    TeletextOutputInvalidHelp,
    TeletextOutputUnreadableBrief,
    TeletextOutputUnreadableHelp,
    TeletextReadinessTitle,
    TeletextReadinessHelp,
    TeletextReadinessDone,
    TeletextReadinessMissing,
    TeletextReadinessAddon,
    TeletextReadinessAddonHelp,
    TeletextReadinessCapacity,
    TeletextCapacityProfileTvguide16,
    TeletextCapacityProfileTvguide16Large,
    TeletextCapacityActive,
    TeletextCapacityCustom,
    TeletextCapacityAbsent,
    TeletextCapacityInvalid,
    TeletextCapacityApplyHelp,
    TeletextCapacityConfirmScope,
    TeletextCapacityImport,
    TeletextCapacityImportReplace,
    TeletextInvalidAuthoringFile,
    TeletextInvalidOutputFile,
    TeletextCapacityReplace,
    TeletextCapacityApply,
    TeletextCapacitySaved,
    TeletextCapacityExists,
    TeletextCapacityScopeUnconfirmed,
    TeletextReadinessRoute,
    TeletextRouteLegacy,
    TeletextRouteHybridBuiltin,
    TeletextRouteHybridScript,
    TeletextRouteHls,
    TeletextRouteFixChannel,
    TeletextRouteFixGlobal,
    TeletextRouteScript,
    TeletextReadinessPublished,
    TeletextReadinessPending,
    TeletextReadinessUnpublished,
    TeletextReadinessBroadcast,
    TeletextReadinessNoOutputs,
    TeletextReadinessDelivering,
    TeletextReadinessFailed,
    TeletextFailureCapacity,
    TeletextFailureDeadline,
    TeletextFailureSource,
    TeletextFailureTransport,
    TeletextDecoderReady,
    TeletextDecoderMissing,
    TeletextDecoderOptions,
    TeletextDecoderHelpFailed,
    TeletextDecoderTextFailed,
    TeletextDecoderBitmapFailed,
    TeletextDecoderOriginalPtsUnavailable,
    SourceTeletextDelivery,
    SourceTeletextDeliveryHelp,
    SourceTeletextDeliveryBurn,
    SourceTeletextDeliveryDvb,
    InvalidSourceTeletextDelivery,
    SourceTeletextDeliveryUnsupported,
    TeletextCarriageReady,
    TeletextCarriageMissing,
    TeletextCarriageInvalid,
    TeletextCarriageOutput,
    NextRuntimeAvailability,
    NextEncoderUnknown,
    NextEncoderUnavailable,
    NextEncoderSoftware,
    NextEncoderFailed,
    NextEncoderNvenc,
    NextOverlayInvalid,
    NextOverlaySchema,
    NextOverlayIncomplete,
    NextSessionContract,
    NextSessionContractBrief,
    JavascriptAudioSelectionTitle,
    JavascriptAudioSelectionHealthy,
    JavascriptAudioSelectionFailures,
    JellyfinStreamIndexesTitle,
    JellyfinStreamIndexesRepairBrief,
    JellyfinStreamIndexesRepair,
    LocalDateAddedRepair,
    LocalDateAddedRepairBrief,
    AddonListDiskUsageTitle,
    AddonListDiskUsageBrief,
    AddonListDiskUsageUnavailable,
    AddonListDiskUsageUnavailableBrief,
    AddonListDiskUsageLine,
    AddonListsCombinedDiskUsageLine,
    AddonMediaListUrl,
    AddonMediaListFolder,
    AddonMediaListFolderHelp,
    DestructiveActions,
    ReconcileEntireSource,
    ReconcileEntireSourceHelp,
    ReconcileQueued,
    ReconcileFailed,
    ResetAndReload,
    ResetAddonMediaListHelp,
    SourceHost,
    ResetRemoves,
    ResetRemovesItems,
    ResetRemovesArtifacts,
    ResetRemovesRuntime,
    ResetRetains,
    ResetRetainsSettings,
    ResetReloadFailureWarning,
    TypeListNameToConfirm,
    ResetQueued,
    ResetAddonMediaListFailed,
    ChapterInput,
    ChapterInputHelp,
    RestoreProviderChapters,
    ManagedByAddon,
    Trash,
    TrashAlreadyEmpty,
    TrashEmpty,
    TrashEmptyConfirm,
    TrashEmptyConfirmHelp,
    TrashSubtitle,
    Troubleshooting,
    TunerCount,
    HdhrDisabledByJwt,
    TvShows,
    Ui,
    Unavailable,
    UnavailableLocalMediaMessage,
    UnavailableRemoteStreamsMessage,
    UseActualTimes,
    UseCustomPlaybackOrder,
    UseChaptersAsMediaItems,
    UseChaptersAsMediaItemsHelp,
    UseGraphicsElementsDuringFiller,
    UseWatermarkDuringFiller,
    UseEmbeddedSubtitles,
    Uuid,
    UntitledItem,
    WindowsStartup,
    WindowsStartupNeedsRepair,
    WindowsStartupUnavailable,
    ActiveTranscodeLimit,
    ActiveTranscodeLimitHelp,
    ActiveTranscodeSuggestionHardware,
    ActiveTranscodeSuggestionSoftware,
    Peak,
    StreamsInUse,
    SuggestedTranscodeLimit,
    Watermarks,
    Width,
    WorkAheadSegmenterLimit,
    WorkAheadSegmenterLimitHelp,
    AccelerationKind,
    AddFfmpegProfile,
    AddProfile,
    AllowBFrames,
    AudioBitrate,
    AudioBufferSize,
    AudioChannels,
    AudioFormat,
    Audio,
    AllowWatermarks,
    BitDepth,
    Copy,
    CopyBlock,
    CopyFailed,
    CopyNameSuffix,
    CopyProfile,
    CopyTemplate,
    Crop,
    DeinterlaceVideo,
    Edit,
    EditBlock,
    EditCollection,
    EditDeco,
    EditDecoTemplate,
    EditFillerPreset,
    EditFfmpegProfile,
    EditMultiCollection,
    EditPlaylist,
    EditRerunCollection,
    EditTemplate,
    FillerKind,
    General,
    HardwareAcceleration,
    HardwareIfPossible,
    NewProfileName,
    ProfileDeleteDefault,
    ProfileDeleteInUse,
    ProfileDeleteFailed,
    NoneOption,
    NumHelp,
    OptionalDisplayTitle,
    TranscodeAudio,
    NormalizeColors,
    NormalizeFramerate,
    NormalizeLoudness,
    TranscodeVideo,
    Off,
    Pad,
    PadNearestFifteenMinutes,
    PadNearestFiveMinutes,
    PadNearestTenMinutes,
    PadNearestThirtyMinutes,
    PadMode,
    PadToNearestMinute,
    PointHelp,
    ProfileCopied,
    ProfileNotFound,
    QsvExtraHardwareFrames,
    Resolution,
    SampleRateKhz,
    SaveDecoTemplate,
    SaveProfile,
    SaveFillerPreset,
    SaveRerunCollection,
    SaveSequentialSchedule,
    SaveTemplate,
    SaveBlock,
    ScaleAndPad,
    ScalingBehavior,
    OutputDynamicRange,
    OutputDynamicRangeCopyHint,
    HdrStaticMetadataHint,
    HdrMasteringDisplay,
    HdrMaxCll,
    HdrMaxFall,
    Software,
    Stretch,
    TargetLoudnessLufs,
    ThreadCountAuto,
    NativeEngineOnlyHelp,
    TonemapAlgorithm,
    VaapiDevicePath,
    VaapiDisplay,
    VaapiDriver,
    Video,
    VideoBitrate,
    VideoBufferSize,
    VideoFormat,
    VideoPreset,
    VideoTune,
    VideoProfile,
    ViewCollection,
    ViewPlaylist,
    AddAll,
    AddAllToCollection,
    AddAllToPlaylist,
    AddedItemToPlaylist,
    AddedArtistToSchedule,
    AddedMovieToSchedule,
    AddedSeasonToSchedule,
    AddedShowToSchedule,
    AddingItem,
    AddingItemToPlaylist,
    Artists,
    ClearSelection,
    Collection,
    CollectionNameRequired,
    CollectionNotFound,
    CollectionRenamed,
    EditAddonMediaListProperties,
    EnterAddonMediaListUrl,
    EnterSearchQuery,
    Episodes,
    LoadingCollections,
    LoadingPlaylistGroups,
    LoadingPlaylists,
    GeneratePlaylist,
    GeneratePlaylistFromSortedAddonMediaListItems,
    MusicVideos,
    NewCollectionName,
    NoMediaMatched,
    SearchPrimaryOnly,
    SearchIncludeVersions,
    NoAddonMediaListsYet,
    NoItemsToAdd,
    NoItemsToPreview,
    NoPlaylistsInGroup,
    PleaseChoosePlaylist,
    RequestFailed,
    Released,
    SaveAs,
    Seasons,
    SeeAll,
    SelectGroup,
    SelectPlaylist,
    SelectSearchCollectionHelp,
    SelectSearchPlaylistHelp,
    Selected,
    SelectCollectionToAddThisMovie,
    SelectPlaylistToAddThisMovie,
    Add,
    AddLibrary,
    Address,
    AddressRequired,
    ApiKey,
    ApiKeyRequired,
    MediaServerDiscoveryFailed,
    AuthorizedRedirecting,
    CheckingEveryTwoSeconds,
    ClickAuthorizePlex,
    ClickPlayoutItemHelp,
    ConfigureConnection,
    SearchAddons,
    SearchItems,
    AllStatuses,
    AddonListsWarningsOnly,
    NoAddonListsWithWarnings,
    AddonListSourceId,
    JellyfinEmptyTitle,
    JellyfinSetupHelp,
    ScanAllLibraries,
    ScanAllSummary,
    LibraryRemovalHelp,
    JellyfinRemovalHelp,
    Connection,
    DeepScanCollections,
    DeepScanLibrary,
    DeepScanConfirmationQuestion,
    DeepScanConfirmationWarning,
    LibraryScanJavascriptRequired,
    DeepScan,
    EditLibrary,
    EnterOnePathPerLine,
    Error,
    Expression,
    ExternalCollections,
    Kind,
    Library,
    LibraryKind,
    LibraryPaths,
    FolderPreview,
    FolderPreviewHelp,
    FolderPreviewCandidates,
    FolderPreviewPartial,
    FolderPreviewUnavailable,
    FolderIgnoredExtension,
    FolderUnsupportedNesting,
    FolderEmptyShow,
    FolderUnreadable,
    FolderRepeated,
    FolderDepthLimit,
    FolderInspected,
    FolderExtras,
    FolderHidden,
    LocalLibraryPathAbsolute,
    LocalLibraryPathExists,
    LocalLibraryPathConflict,
    LocalLibraries,
    LocalPath,
    MediaKind,
    NoLibrariesConfigured,
    NoPlayoutItemsInWindow,
    NoPlayoutsFound,
    NoSchedulingContext,
    NoPathReplacements,
    Paths,
    PathReplacements,
    PlexSignInHelp,
    Remote,
    RemotePath,
    Remove,
    RemoveBlockFromTemplate,
    RemoveContent,
    Retry,
    Saved,
    Saving,
    QuickScan,
    ScanCollections,
    ScanFailed,
    ScanLibrary,
    ScanQueued,
    Scanning,
    Server,
    ServerAddress,
    PlexRefreshFailed,
    ReauthenticatePlex,
    PlexMissingServer,
    PlexMissingHelp,
    PlexSignedOutHelp,
    PlexRemoveServerHelp,
    PlexSignInFailed,
    SignIn,
    SignOut,
    SignedOut,
    SignInToPlex,
    SignOutOfPlex,
    Sync,
    WaitingForPlexAuthorization,
    AddChannel,
    ChannelPackageImport,
    ChannelPackageFile,
    ChannelPackageHelp,
    ChannelPackageReview,
    ChannelPackageBundled,
    ChannelPackageHost,
    ChannelPackageScope,
    ChannelPackageCreate,
    ChannelPackageCreated,
    ChannelPackageManage,
    ChannelPackageNone,
    ChannelPackageManageHelp,
    ChannelPackageManageFailed,
    ChannelPackageRefresh,
    ChannelPackageRefreshQueued,
    ChannelPackageDailyStart,
    ChannelPackageDailyStop,
    ChannelPackageDailyEnabled,
    ChannelPackageDailyDisabled,
    ChannelPackageDetach,
    ChannelPackageDetachScope,
    ChannelPackageDetached,
    ChannelPackageReplace,
    ChannelPackageReplaceScope,
    ChannelPackageReplaced,
    ChannelPackageImported,
    ChannelPackageReady,
    ChannelPackageRetained,
    ChannelPackageActiveBundle,
    ChannelPackageLastAttempt,
    ChannelPackageRecovery,
    ChannelPackageRetried,
    ChannelPackageNoProvider,
    ChannelPackageAmbiguous,
    ChannelPackageUnsupported,
    ChannelPackageProviderFailed,
    ChannelPackageNotSingle,
    ChannelPackageUnavailable,
    ChannelPackageUnknown,
    ChannelPackageInterrupted,
    ChannelProgramming,
    ChannelProgrammingPending,
    ChannelProgrammingFeed,
    ChannelProgrammingUnresolved,
    ChannelProgrammingPublication,
    ChannelPackageCancelled,
    ChannelPackageInvalid,
    ChannelPackageTooLarge,
    ChannelPackageStale,
    ChannelPackageConflict,
    ChannelPackageFailed,
    ChannelPackageHealth,
    ChannelPackageArtworkMissing,
    ChannelPackageArtworkMissingBrief,
    Any,
    BlockPlayoutTroubleshooting,
    BlockPlayoutHistory,
    Categories,
    CategoriesHelp,
    Channel,
    ChannelCouldNotBeSaved,
    ChannelDisabled,
    ChannelHiddenFromEpg,
    ChannelLogo,
    ChannelLogoPreview,
    ChannelLogoUploadFailed,
    Check,
    Continuous,
    DateAndTime,
    DefaultOption,
    DefaultSchedule,
    DeleteChannel,
    DownloadMediaSample,
    DownloadResults,
    DisableWatermarks,
    EditChannel,
    EditChannelNumbers,
    EditNumbers,
    ExternalLogoUrl,
    Fail,
    Fallback,
    FallbackFiller,
    FfmpegProfile,
    FirstPage,
    FirstRunPlaybackOrder,
    Forced,
    GenerateSubtitles,
    Generated,
    Details,
    Full,
    Group,
    FfmpegRuntime,
    FfmpegRuntimeDownloaded,
    FfmpegRuntimeLatestRelease,
    FfmpegRuntimeRelease,
    FfmpegRuntimeSource,
    FfmpegRuntimeSourceDownloaded,
    FfmpegRuntimeSourceManaged,
    FfmpegRuntimeSourceOverride,
    FfmpegRuntimeSourcePath,
    FfmpegRuntimeSourceUnknown,
    FfmpegRuntimeUpdateAvailable,
    FfmpegRuntimeUpdateCheckFailed,
    FfmpegRuntimeUpdateFailed,
    FfmpegRuntimeUpToDate,
    FfmpegRuntimeUpdated,
    FfmpegRuntimeVersion,
    HealthNoPersistedRun,
    MainNavigation,
    SkipToMainContent,
    HealthAutoRefresh,
    HealthCheckResults,
    HealthPersistedRunHelp,
    HistoryDetails,
    HlsDirect,
    HlsSegmenter,
    Hours,
    IdleBehavior,
    IdleBehaviorHelp,
    Info,
    Import,
    IsEnabled,
    Json,
    KeepRunning,
    Key,
    LastMidFillerHelp,
    LastPage,
    Level,
    LoadingMediaInfo,
    Logs,
    PlaybackSpeed,
    Logo,
    MediaItem,
    Message,
    MissingMediaItemQueryParameter,
    Mirror,
    MirrorOptionsHelp,
    MirrorSourceChannel,
    MusicVideoCreditsMode,
    MusicVideoCreditsTemplate,
    NoMatchingRecordsFound,
    NoFfmpegProfiles,
    NoBlockPlayoutSelected,
    NoBlocks,
    NoHistory,
    NoMessages,
    NvidiaCapabilitiesNotCollected,
    NotApplicable,
    NotAvailable,
    Number,
    OnDemand,
    MatchedPointsHelp,
    Packets,
    Pass,
    ParityDebt,
    PcrFindings,
    Pids,
    PlaybackTroubleshooting,
    Play,
    PlayoutTimeline,
    PlayoutMode,
    PlayoutModeHelp,
    PlayoutOffset,
    PlayoutSource,
    PlayoutSourceHelp,
    Preview,
    PreviewBlockPlayout,
    PreviewChannel,
    ChannelPreview,
    ReloadStream,
    StopPreview,
    OpenFullPlayer,
    BackToChannels,
    NowPlaying,
    UpNext,
    ProgrammeGuide,
    EpgPreview,
    EpgPreviewDescription,
    EpgBlockNames,
    EpgZoom,
    EpgZoomIn,
    EpgZoomOut,
    EpgHourUnit,
    EpgNow,
    NoEpgChannels,
    ScheduleGap,
    Filler,
    NoProgramming,
    ChannelDisabledPreview,
    ChannelNotAiring,
    ChannelNoPlayout,
    PreviewIdle,
    PreviewConnecting,
    PreviewLive,
    PreviewErrorSlate,
    PreviewOutputUnknown,
    PreviewPaused,
    PreviewRecovering,
    PreviewStopped,
    PreviewUnsupported,
    PreviewAuthorizationFailed,
    PreviewQueued,
    PreviewRunning,
    PreviewCompleted,
    PreviewCancelling,
    PreviewProgrammeSeek,
    PreviewProgrammeSeekHelp,
    PreviewTimestamp,
    PreviewStartHelp,
    PreviewStartRequired,
    PreviewStartInvalid,
    PreviewAlreadyRunning,
    PreviewCleanupUnconfirmed,
    PreviewConfigurationInvalid,
    PreviewStartupFailed,
    PreviewUnavailable,
    PreviewCapacityReached,
    PreviewNetworkError,
    PreviewMediaError,
    PreviewDerivativeNote,
    JavascriptRequiredPlayback,
    ConfirmStopTranscodeSession,
    PreviewPlaylistPlayout,
    PreferredAudioTitle,
    PreferredSubtitleLanguage,
    QsvCapabilitiesNotCollected,
    RawSampleArchived,
    RemoveStoredLogo,
    Report,
    RetainRawSample,
    RunId,
    SaveChannel,
    SaveChannels,
    Second,
    Seconds,
    SelectProfile,
    SequentialSchedule,
    SequentialScheduleValidation,
    Services,
    SeekSeconds,
    Schema,
    ShowDisabled,
    TeletextEnabled,
    ShowInEpg,
    XmltvBlockNames,
    SlugSeconds,
    SlugSecondsHelp,
    SongVideoMode,
    Song,
    SortById,
    SortByLevel,
    SortByName,
    SortByTimestamp,
    Stable,
    StopOnDisconnect,
    StabilityMeter,
    StopScheduling,
    StopSchedulingBlockItems,
    StopTranscodeSession,
    StartFromBeginning,
    StreamSelector,
    StreamSelectorMode,
    StreamingEngine,
    NextEngineTextSubtitleMode,
    NextEngineTextSubtitleModeHelp,
    InvalidNextEngineTextSubtitleMode,
    SubtitleBurn,
    SubtitleConvertIfPossible,
    PreviewCaptions,
    InvalidStreamingEngine,
    StreamingMode,
    Styles,
    Summary,
    Subtitle,
    SubtitleMode,
    UseChannelSetting,
    ScheduleSubtitleModeHelp,
    SubtitleModeHelp,
    Timestamp,
    Timeline,
    Target,
    Tags,
    Tools,
    TranscodeMode,
    TranscodeModeHelp,
    TsdDuckVersion,
    TroubleshootPlayback,
    TroubleshootChannel,
    TroubleshootingReports,
    TroubleshootingPlaybackStartDebt,
    UnableToLoadMediaInfo,
    UnableToLoadPlaybackTroubleshooting,
    UploadLogo,
    UploadLogoHelp,
    Warning,
    Watermark,
    WatermarkIds,
    WatermarkMode,
    Window,
    WithProgress,
    Writers,
    Validate,
    Yaml,
    YamlFile,
    Messages,
    CollectionName,
    MediaItemType,
    MediaItemTitle,
    ActualSize,
    AnalysisJson,
    ArchivePath,
    AddWatermark,
    AspectRatioGuides,
    BottomLeft,
    BottomMiddle,
    BottomRight,
    CopyWatermark,
    CopyOf,
    Completed,
    ContinuityFindings,
    CurrentImage,
    Custom,
    ChannelLogoPreviewUnavailable,
    DeleteWatermark,
    DurationSeconds,
    DangerButton,
    DeleteDialog,
    Decrement,
    EditWatermark,
    EnableWatermarkToPreview,
    DisabledButton,
    Dialogs,
    Frequency,
    GeneratingPreview,
    HorizontalMarginPercent,
    GuideFourThree,
    Identity,
    Image,
    ImageSource,
    Intermittent,
    IntermittentTiming,
    LeftMiddle,
    Location,
    MiddleCenter,
    Mode,
    PublicMpegTs,
    Minutes,
    Moods,
    ModalCancelled,
    ModalConfirmed,
    NewName,
    NativeAssetDimensions,
    NextWatermark,
    Opacity,
    OpacityExpression,
    OpacityOneToHundred,
    InternalMpegTs,
    Permanent,
    PerPass,
    PlaceWithinSourceContent,
    Placement,
    PlacementPreview,
    PreviewFailed,
    PreviewReferenceFullHd,
    PreviousWatermark,
    RightMiddle,
    SaveWatermark,
    SampleBytes,
    SampleUrl,
    Scaled,
    SelectCustomImageToPreview,
    Size,
    StandardError,
    StandardOutput,
    Status,
    TopLeft,
    TopMiddle,
    TopRight,
    UploadFailed,
    UploadImage,
    UnsavedChanges,
    UnsavedWatermarkChangesMessage,
    VerticalMarginPercent,
    WatermarkCopied,
    WatermarkNotFound,
    WatermarkPlacementPreview,
    WatermarkPreview,
    WatermarkNavigation,
    WidthPercent,
    ZIndex,
    DiscardChanges,
    XmltvBlockBehavior,
    XmltvTimeZone,
    Xmltv,
    Inherit,
    Override,
    Replace,
    TrimToFit,
    Yes,
    Buttons,
    CheckValue,
    ChannelName,
    ChannelNumber,
    EnterName,
    ErrorOccurred,
    ErrorToast,
    ExampleModal,
    ExampleModalBody,
    FormInputs,
    Icons,
    IncrementBadge,
    InfoToast,
    JustFyi,
    LinkButton,
    NumValue,
    OpenModal,
    OperationSucceeded,
    PagedTableDemo,
    PrimaryButton,
    SecondaryButton,
    SelectValue,
    SomethingMightBeWrong,
    SuccessToast,
    TextButton,
    TextValue,
    Toasts,
    WarningToast,
    YamlScript,
    // Playouts page (Pages/Playouts.razor)
    AddPlayout,
    ClassicScheduleMenu,
    BlockScheduleMenu,
    SequentialScheduleMenu,
    ScriptedScheduleMenu,
    JsonDizqueTvScheduleMenu,
    ResetAllPlayouts,
    PlayoutBuildQueued,
    PlayoutBuildsQueued,
    SearchForPlayouts,
    PlayoutDetail,
    ShowFiller,
    EditPlayout,
    RefreshPlayout,
    ResetPlayout,
    RebuildPlayout,
    PlayoutRebuildMode,
    ContinuePlayout,
    PlayoutContinueHelp,
    PlayoutRefreshHelp,
    PlayoutResetHelp,
    KeepCurrentProgramme,
    KeepCurrentProgrammeHelp,
    ReplaceCurrentProgrammeHelp,
    QueuePlayoutBuild,
    InvalidPlayoutBuildMode,
    PlayoutContinueStateIncomplete,
    PlayoutClassicTimelineRejected,
    ScheduleReset,
    SchedulePlayoutReset,
    EditExternalJsonFile,
    DeletePlayout,
    Troubleshoot,
    DailyResetTime,
    DoNotAutomaticallyReset,
    SaveChanges,
    ExternalJsonFileLabel,
    EditExternalJsonFilePrompt,
    UnscheduledPlayoutItem,
    DisabledChannelsAlreadyHavePlayout,
    ProgramSchedule,
    SequentialScheduleFileHelp,
    BlockTemplatesAddedLater,
    UnsupportedPlayoutKind,
    ClassicPlayout,
    ClassicPlayoutState,
    ScriptedPlayoutState,
    ScriptedTeletextOverrideUnavailable,
    ScriptedTeletextGenerationUnavailable,
    BlockPlayoutState,
    YamlPlayoutState,
    ExternalJsonPlayoutState,
    ExternalJsonDirectHelp,
    ExternalJsonAcceptedHelp,
    ExternalJsonSourceHelp,
    ExternalJsonInvalidHelp,
    ExternalJsonSourceChangedHelp,
    ExternalJsonNextHelp,
    ExternalJsonExpiredHelp,
    ExternalJsonBuildFailedHelp,
    ExternalJsonDirect,
    ExternalJsonControlled,
    AcceptedRevision,
    PlayoutContinuityUnavailable,
    BlockPlayoutEmpty,
    ScriptedTimelineRejected,
    ScanRefreshState,
    SubtitleEncoding,
    SubtitleEncodingBrief,
    SubtitleEncodingMessage,
    SubtitleCleanup,
    SubtitleCleanupMessage,
    SubtitleCleanupBrief,
    SubtitleCacheRepairPendingMessage,
    SubtitleCacheRepairPendingBrief,
    ArtworkOrphans,
    ArtworkOrphansMessage,
    ArtworkOrphansBrief,
    ArtworkCardinality,
    HlsLiveDelivery,
    Av1OutputCompatibility,
    BlockPlayout,
    ScriptedPlayout,
    AlternateSchedules,
    EditAlternateSchedules,
    PlayoutTemplates,
    EditTemplates,
    DefaultDeco,
    EnableDefaultDeco,
    SaveDefaultDeco,
    SaveScriptedSchedule,
    EraseItems,
    ErasedPlayoutItems,
    SavedDefaultDeco,
    SavedScriptedSchedule,
    Maintenance,
    SaveAlternateSchedules,
    AddAlternateSchedule,
    SaveTemplates,
    PreviewCalendar,
    EditContent,
    PlayoutNestedCatchAllHelp,
    PlayoutNestedPriorityHelp,
    DaysOfWeek,
    DaysOfMonth,
    Months,
    LimitToDateRange,
    StartDay,
    EndDay,
    Enable,
    Up,
    Down,
    Weekdays,
    Weekends,
    Sunday,
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    January,
    February,
    March,
    April,
    May,
    June,
    July,
    August,
    September,
    October,
    November,
    December,
    JanuaryShort,
    FebruaryShort,
    MarchShort,
    AprilShort,
    MayShort,
    JuneShort,
    JulyShort,
    AugustShort,
    SeptemberShort,
    OctoberShort,
    NovemberShort,
    DecemberShort,
    ElementGroups,
    ElementGroupDescription,
    ElementGroupAdd,
    ElementGroupSearch,
    ElementGroupAllTypes,
    ElementGroupWithText,
    ElementGroupWithGraphics,
    ElementGroupWithBoth,
    ElementGroupAllChannels,
    ElementGroupUnlinked,
    ElementGroupLinkedTo,
    ElementGroupItem,
    ElementGroupItems,
    ElementGroupPage,
    ElementGroupPages,
    ElementGroupGraphic,
    ElementGroupGraphics,
    ElementGroupChannel,
    ElementGroupChannels,
    ElementGroupOne,
    ElementGroupMany,
    ElementGroupLink,
    ElementGroupExport,
    ElementGroupEmpty,
    ElementGroupHelp,
    ElementGroupHelpBody,
    ElementGroupJs,
    ElementGroupEdit,
    ElementGroupName,
    ElementGroupElements,
    ElementGroupFind,
    ElementGroupByName,
    ElementGroupSave,
    ElementGroupLinkChannels,
    ElementGroupFindChannel,
    ElementGroupByNumber,
    ElementGroupAlreadyLinked,
    ElementGroupLinkHelp,
    ElementGroupReview,
    ElementGroupImpact,
    ElementGroupUsed,
    ElementGroupShared,
    ElementGroupResolve,
    ElementGroupReuse,
    ElementGroupUse,
    ElementGroupSkip,
    ElementGroupSkipped,
    ElementGroupUnlink,
    ElementGroupNewLink,
    ElementGroupUpdated,
    ElementGroupNoChange,
    ElementGroupRetained,
    ElementGroupRemoved,
    ElementGroupUnchanged,
    ElementGroupKeepItems,
    ElementGroupRename,
    ElementGroupStream,
    ElementGroupPending,
    ElementGroupPendingHelp,
    ElementGroupPublish,
    ElementGroupExportTitle,
    ElementGroupInFile,
    ElementGroupFiles,
    ElementGroupIncludes,
    ElementGroupImages,
    ElementGroupFonts,
    ElementGroupExcluded,
    ElementGroupExportHelp,
    ElementGroupDownload,
    ElementGroupMissing,
    ElementGroupMissingHelp,
    ElementGroupBlocked,
    ElementGroupLocal,
    ElementGroupInvalid,
    ElementGroupDuplicate,
    ElementGroupDuplicatePage,
    ElementGroupStale,
    ElementGroupUnavailable,
    TeletextElementInGroup,
    ElementGroupNoPublication,
    ElementGroupOutputOff,
    ElementGroupNoFreePage,
    ElementGroupExportUnavailable,
    TeletextElements,
    TeletextElementsHelp,
    NoTeletextElements,
    NoTeletextElementsHelp,
    UploadTeletextPage,
    UploadTeletextPageHelp,
    TeletextElementChannelErrorElement,
    TeletextElementChannelErrorPageInUse,
    TeletextElementChannelSaved,
    TeletextElementChannelRemoved,
    TeletextElementChannelClash,
    TeletextElementChannelLinked,
    TeletextElementChannelKind,
    TeletextElementChannelUnavailable,
    TeletextElementChannelOneOn,
    TeletextElementChannelCountOn,
    TeletextElementChannelEmptyHelp,
    TeletextElementChannelNoLibrary,
    TeletextElementChannelAllLinked,
    TeletextElementChannelElement,
    TeletextElementChannelPage,
    TeletextElementChannelPageHelp,
    TeletextElementChannelAdd,
    TeletextElementChannelBroadcastHelp,
    TeletextCustomPageIssuePageNumber,
    TeletextCustomPageIssueUnsetField,
    TeletextCustomPageIssueUnreadable,
    TeletextCustomPageIssueDoubleHeight,
    TeletextCustomPagesBlocked,
    TeletextElementChannelLibrary,
    TeletextElementChannelState,
    TeletextElementChannelOn,
    TeletextElementAdvanced,
    TeletextElementCharacterSet,
    TeletextElementCountChannels,
    TeletextElementOneChannel,
    TeletextElementCountFieldsLinked,
    TeletextElementOneFieldLinked,
    TeletextElementCountFieldsToChoose,
    TeletextElementOneFieldToChoose,
    TeletextElementCountSubpages,
    TeletextElementOneSubpage,
    TeletextElementDeleteConfirm,
    TeletextElementDeleteConfirmUsed,
    TeletextElementDeleteElement,
    TeletextElementDeleted,
    TeletextElementDetails,
    TeletextElementDownloadTti,
    TeletextElementEnhancementPackets,
    TeletextElementErrorConfirmDelete,
    TeletextElementErrorCycle,
    TeletextElementErrorDamaged,
    TeletextElementErrorDuplicateName,
    TeletextElementErrorEmpty,
    TeletextElementErrorFields,
    TeletextElementErrorFormat,
    TeletextElementErrorName,
    TeletextElementErrorPageNumber,
    TeletextElementErrorStale,
    TeletextElementErrorTooLarge,
    TeletextElementField,
    TeletextElementFieldChooseData,
    TeletextElementFieldData,
    TeletextElementFieldLinks,
    TeletextElementFieldLinksHelp,
    TeletextElementFieldMarkerTip,
    TeletextElementFieldMarkerTipTitle,
    TeletextElementFieldPosition,
    TeletextElementFieldsCutHelp,
    TeletextElementFile,
    TeletextElementFileFormatsHelp,
    TeletextElementFileHelp,
    TeletextElementFileName,
    TeletextElementHeaderRowHelp,
    TeletextElementLevel1PreviewNote,
    TeletextElementLinked,
    TeletextElementNewVersion,
    TeletextElementNewVersionHelp,
    TeletextElementNoFields,
    TeletextElementNotFound,
    TeletextElementNotUsed,
    TeletextElementOff,
    TeletextElementPageNumber,
    TeletextElementPreviewAsDesigned,
    TeletextElementPreviewWith,
    TeletextElementRevision,
    TeletextElementSaveDetails,
    TeletextElementSaveFieldLinks,
    TeletextElementSavedDetails,
    TeletextElementSavedFields,
    TeletextElementSavedReplaced,
    TeletextElementSavedUploaded,
    TeletextElementShowPreview,
    TeletextElementSourceChannelName,
    TeletextElementSourceChannelNumber,
    TeletextElementSourceDate,
    TeletextElementSourceFormat,
    TeletextElementSourceNextStart,
    TeletextElementSourceNextTitle,
    TeletextElementSourceNowStart,
    TeletextElementSourceNowTitle,
    TeletextElementSourceStatic,
    TeletextElementSourceTime,
    TeletextElementSourceUnset,
    TeletextElementStaticTextPlaceholder,
    TeletextElementStepPutOnChannel,
    TeletextElementStepUploaded,
    TeletextElementSteps,
    TeletextElementSubpage,
    TeletextElementSubpageCycle,
    TeletextElementSubpageCycleHelp,
    TeletextElementSuggestedPageNumber,
    TeletextElementSuggestedPageNumberHelp,
    TeletextElementUpdatedAt,
    TeletextElementUploadNewVersion,
    TeletextElementUsageEmpty,
    TeletextElementUsedOn,
    TeletextElementUsedOnHelp,
    TeletextElementWarningEnhancements,
    TeletextElementWarningExtraPages,
    TeletextElementWarningLanguage,
    TeletextElementWarningSkippedRecords,
    TeletextElementWarningSubpages,
}

pub const ALL_TEXT_KEYS: &[TextKey] = &[
    TextKey::ShowExplanation,
    TextKey::HideExplanation,
    TextKey::Center,
    TextKey::FilePath,
    TextKey::Format,
    TextKey::GraphicsAuthoringInvalid,
    TextKey::GraphicsAuthoringPreviewFailed,
    TextKey::GraphicsBaseStyle,
    TextKey::GraphicsDisappear,
    TextKey::GraphicsEndBehavior,
    TextKey::GraphicsEpgEntries,
    TextKey::GraphicsExport,
    TextKey::GraphicsFixedSize,
    TextKey::GraphicsFontDirectory,
    TextKey::GraphicsFontFamily,
    TextKey::GraphicsFontSize,
    TextKey::GraphicsGeometry,
    TextKey::GraphicsHold,
    TextKey::GraphicsHoldSeconds,
    TextKey::GraphicsLineHeight,
    TextKey::GraphicsLoop,
    TextKey::GraphicsLuaCommand,
    TextKey::GraphicsMissingFont,
    TextKey::GraphicsMissingMedia,
    TextKey::GraphicsMissingVariable,
    TextKey::GraphicsPixelX,
    TextKey::GraphicsPixelY,
    TextKey::GraphicsPreviewVariables,
    TextKey::GraphicsRealPreview,
    TextKey::GraphicsScaleWidth,
    TextKey::GraphicsScriptArgs,
    TextKey::GraphicsSourceContent,
    TextKey::GraphicsStartSeconds,
    TextKey::GraphicsTextAlign,
    TextKey::GraphicsTextColor,
    TextKey::GraphicsTextFit,
    TextKey::GraphicsTextWidth,
    TextKey::GraphicsWrap,
    TextKey::GraphicsYaml,
    TextKey::Left,
    TextKey::None,
    TextKey::PixelFormat,
    TextKey::ProgrammeSeekSeconds,
    TextKey::Right,
    TextKey::GraphicsDrawvgTypography,
    TextKey::GraphicsDrawtextTypography,
    TextKey::GraphicsGeometryHelp,
    TextKey::GraphicsJpegXlHelp,
    TextKey::GraphicsLuaHelp,
    TextKey::GraphicsRealPreviewHelp,
    TextKey::GraphicsYamlHelp,
    TextKey::ItemDetailsNotRequested,
    TextKey::ItemDetailsFailed,
    TextKey::ItemDetailsRetry,
    TextKey::ItemProviderPlayback,
    TextKey::ItemPosition,
    TextKey::ItemPrevious,
    TextKey::ItemNext,
    TextKey::ItemBack,
    TextKey::ItemTools,
    TextKey::ItemEpisodePosition,
    TextKey::ItemNumbered,
    TextKey::ItemUnnumberedHelp,
    TextKey::ItemNumberingHelp,
    TextKey::ItemMetadata,
    TextKey::ItemMetadataHelp,
    TextKey::ItemSaveHelp,
    TextKey::ItemEditNumbering,
    TextKey::ItemReplacementHelp,
    TextKey::ItemReplacementPending,
    TextKey::ItemSearchReplacement,
    TextKey::ItemRemoveReplacement,
    TextKey::ItemInformation,
    TextKey::ItemInformationHelp,
    TextKey::ItemSavedToolsHelp,
    TextKey::ItemViewMedia,
    TextKey::ItemSavedValue,
    TextKey::ItemFromList,
    TextKey::ItemUseListSetting,
    TextKey::ItemOverride,
    TextKey::ItemPackageDefault,
    TextKey::ItemPreviewOptions,
    TextKey::ItemAccessActive,
    TextKey::OpenItemInNewTab,
    TextKey::BulkItemsToChange,
    TextKey::BulkScopeHelp,
    TextKey::BulkDetectSeasons,
    TextKey::BulkFirstSeason,
    TextKey::BulkReviewChanges,
    TextKey::BulkPreviewSaves,
    TextKey::BulkPreviewNothing,
    TextKey::BulkApplyNumbering,
    TextKey::BulkApplyChanges,
    TextKey::BulkCancelPreview,
    TextKey::ActiveFilter,
    TextKey::AddonWorkspaceLengthFilter,
    TextKey::AddonWorkspaceMinimumLength,
    TextKey::AddonWorkspaceMaximumLength,
    TextKey::AddonWorkspaceUnknownLength,
    TextKey::AddonWorkspaceLengthHelp,
    TextKey::AddonWorkspaceReviewLatest,
    TextKey::AddonWorkspaceReviewRetained,
    TextKey::AddonWorkspaceStreamHelp,
    TextKey::AddonWorkspaceDownloadHelp,
    TextKey::AddonWorkspaceNewHelp,
    TextKey::AddonWorkspaceNoOptions,
    TextKey::AddonWorkspaceSizeLimit,
    TextKey::AddonWorkspaceItems,
    TextKey::AddonWorkspaceSettings,
    TextKey::AddonWorkspacePlayback,
    TextKey::AddonWorkspaceActivity,
    TextKey::AddonWorkspaceSections,
    TextKey::AddonWorkspaceSaveSettings,
    TextKey::AddonWorkspaceSaveItem,
    TextKey::AddonWorkspaceSaveNumbering,
    TextKey::AddonWorkspacePublish,
    TextKey::AddonWorkspacePublished,
    TextKey::AddonWorkspacePending,
    TextKey::AddonWorkspacePreparationRequired,
    TextKey::AddonWorkspaceListBlockers,
    TextKey::AddonWorkspaceBlockedItems,
    TextKey::AddonWorkspaceRecheckDraft,
    TextKey::AddonWorkspacePreparing,
    TextKey::AddonWorkspaceAddIncomplete,
    TextKey::AddonWorkspacePreparationFailed,
    TextKey::AddonWorkspaceIncludeSelected,
    TextKey::AddonWorkspaceExcludeSelected,
    TextKey::AddonWorkspaceInclusionHelp,
    TextKey::AddonWorkspacePublicationFailed,
    TextKey::AddonWorkspacePublicationRestoredHelp,
    TextKey::AddonWorkspaceParentMetadataPreserved,
    TextKey::AddonWorkspaceImporting,
    TextKey::AddonWorkspaceImportingHelp,
    TextKey::AddonWorkspaceImportSteps,
    TextKey::AddonWorkspaceChooseProvider,
    TextKey::AddonWorkspaceExcluded,
    TextKey::AddonWorkspaceSort,
    TextKey::AddonWorkspaceAscending,
    TextKey::AddonWorkspaceDescending,
    TextKey::AddonWorkspaceItemDate,
    TextKey::AddonWorkspaceSelectVisible,
    TextKey::AddonWorkspaceDeselectVisible,
    TextKey::AddonWorkspaceSelectFirst,
    TextKey::AddonsNoneInstalled,
    TextKey::AddonsNoneAvailable,
    TextKey::AddonsSetupHelp,
    TextKey::AddonConfigurationSavedRecheck,
    TextKey::AddonCheckRequired,
    TextKey::AddonCheckPending,
    TextKey::RetryPreparation,
    TextKey::PreparationFailedItems,
    TextKey::PreparationFailureFailed,
    TextKey::PreparationFailureInputChanged,
    TextKey::PreparationFailureInvalidRequest,
    TextKey::PreparationFailureCancelled,
    TextKey::PreparationFailureAttemptsExhausted,
    TextKey::PreparationFailureStorageFull,
    TextKey::PreparationFailureUnsupported,
    TextKey::PreviousSavedRevision,
    TextKey::AddonWorkspacePreparationActivity,
    TextKey::AddonWorkspaceBulk,
    TextKey::AddonWorkspaceSelection,
    TextKey::AddonWorkspaceOffPage,
    TextKey::AddonWorkspaceDiscard,
    TextKey::AddonWorkspaceSelected,
    TextKey::AddonWorkspaceMatching,
    TextKey::AddonWorkspacePage,
    TextKey::AddonWorkspaceAccess,
    TextKey::AddonWorkspaceRetained,
    TextKey::PreparationTasks,
    TextKey::PreparationAffectedItems,
    TextKey::PreparationIntervals,
    TextKey::PreparationDownloads,
    TextKey::PreparationSubtitles,
    TextKey::PreparationQueued,
    TextKey::PreparationRunning,
    TextKey::PreparationWaiting,
    TextKey::PreparationNotQueued,
    TextKey::LastActivity,
    TextKey::AddonAccessUnknownFailure,
    TextKey::TechnicalDetails,
    TextKey::AddonPermissionNetworkHelp,
    TextKey::AddonPermissionMediaHelp,
    TextKey::AddonPermissionFfmpegHelp,
    TextKey::AddonPermissionCommandHelp,
    TextKey::AddonWorkspaceSaveConflict,
    TextKey::AddonWorkspaceSaveInvalid,
    TextKey::AddonWorkspaceSaveStorage,
    TextKey::AddonWorkspaceLoadIncomplete,
    TextKey::AddonWorkspaceNavigation,
    TextKey::AddonWorkspaceSeasonOnly,
    TextKey::AddonWorkspaceSeasonPerYear,
    TextKey::AddonWorkspaceYearDatesIncomplete,
    TextKey::AddonWorkspacePageSize,
    TextKey::AddonAccessTest,
    TextKey::AddonAccessHelp,
    TextKey::AddonAccessSaveFirst,
    TextKey::AddonAccessError,
    TextKey::AddonAccessNotChecked,
    TextKey::AddonAccessQueued,
    TextKey::AddonAccessRunning,
    TextKey::AddonAccessWaiting,
    TextKey::AddonAccessCancelled,
    TextKey::AddonAccessStale,
    TextKey::AddonAccessAccessible,
    TextKey::AddonAccessProfileUnavailable,
    TextKey::AddonAccessProfileLocked,
    TextKey::AddonAccessDecryptionFailed,
    TextKey::AddonAccessRestricted,
    TextKey::AddonLocalPlaybackAvailable,
    TextKey::AddonDerivedMetadataLimited,
    TextKey::AddonOptionSchemaChanged,
    TextKey::AddonAccessNextAttempt,
    TextKey::AddonAccessExpires,
    TextKey::AddonAccessRefresh,
    TextKey::AddonOptionsCurrentFilter,
    TextKey::AddonOptions,
    TextKey::AddonOptionsDraftHelp,
    TextKey::AddonOptionsProvisional,
    TextKey::AddonOptionsListDefault,
    TextKey::AddonOptionsInherited,
    TextKey::AddonOptionsOverride,
    TextKey::AddonOptionsFiniteOnly,
    TextKey::AddonOptionsResetPackage,
    TextKey::AddonOptionsResetList,
    TextKey::AddonOptionsMixed,
    TextKey::AddonOptionsPreviewHelp,
    TextKey::AddonOptionsBefore,
    TextKey::AddonOptionsAfter,
    TextKey::AddonOptionsConflict,
    TextKey::AddonOptionsNone,
    TextKey::JukeboxWorker,
    TextKey::JukeboxEncoding,
    TextKey::JukeboxIslands,
    TextKey::JukeboxIslandHint,
    TextKey::JukeboxFirst,
    TextKey::JukeboxLast,
    TextKey::JukeboxSwap,
    TextKey::JukeboxDeskClips,
    TextKey::JukeboxDeskContent,
    TextKey::JukeboxDeskIntervals,
    TextKey::JukeboxDeskFind,
    TextKey::JukeboxDeskOwn,
    TextKey::JukeboxDeskRanges,
    TextKey::JukeboxDeskHint,
    TextKey::JukeboxDeskSelected,
    TextKey::JukeboxDeskOtherPage,
    TextKey::JukeboxDeskMove,
    TextKey::JukeboxDeskInsert,
    TextKey::JukeboxDeskExchange,
    TextKey::JukeboxDeskShift,
    TextKey::JukeboxDeskChanges,
    TextKey::JukeboxDeskSave,
    TextKey::JukeboxDeskPage,
    TextKey::JukeboxDeskPaste,
    TextKey::JukeboxDeskNextFree,
    TextKey::JukeboxDeskPrevFree,
    TextKey::JukeboxDeskCode,
    TextKey::JukeboxDeskReady,
    TextKey::JukeboxDeskWithdraw,
    TextKey::JukeboxDeskDraftHint,
    TextKey::JukeboxDeskExchangeHint,
    TextKey::JukeboxDeskFree,
    TextKey::JukeboxDeskSource,
    TextKey::JukeboxRearrange,
    TextKey::JukeboxRearrangeHelp,
    TextKey::JukeboxRearrangeInvalid,
    TextKey::JukeboxStart,
    TextKey::JukeboxAssign,
    TextKey::JukeboxBulk,
    TextKey::JukeboxOccupied,
    TextKey::JukeboxRange,
    TextKey::JukeboxCooldowns,
    TextKey::JukeboxVideoMinutes,
    TextKey::JukeboxArtistMinutes,
    TextKey::JukeboxCooldownHint,
    TextKey::JukeboxCooldownEffective,
    TextKey::JukeboxRequestGraphic,
    TextKey::JukeboxShowRequestQr,
    TextKey::JukeboxPageDefaultTitle,
    TextKey::JukeboxPageDefaultPrompt,
    TextKey::JukeboxPageCodeLabel,
    TextKey::JukeboxPageCodeHint,
    TextKey::JukeboxPageContinue,
    TextKey::JukeboxPageConfirmHeading,
    TextKey::JukeboxPageConfirmRequest,
    TextKey::JukeboxPageOtherCode,
    TextKey::JukeboxPageAvailableVideos,
    TextKey::JukeboxPageUnknownCode,
    TextKey::JukeboxPageInvalidCode,
    TextKey::JukeboxPageRateLimited,
    TextKey::JukeboxPageChanged,
    TextKey::JukeboxPageCookies,
    TextKey::JukeboxPageClosed,
    TextKey::JukeboxPageYourRequest,
    TextKey::JukeboxPageStepReceived,
    TextKey::JukeboxPageStepApproved,
    TextKey::JukeboxPageStepQueued,
    TextKey::JukeboxPageStepOnTv,
    TextKey::JukeboxPageStepStopped,
    TextKey::JukeboxPageAroundTime,
    TextKey::JukeboxPageWaitingApproval,
    TextKey::JukeboxPageWaitingSlot,
    TextKey::JukeboxPageDelayed,
    TextKey::JukeboxScheduleFailed,
    TextKey::JukeboxUnconfirmed,
    TextKey::JukeboxEmptyQueue,
    TextKey::JukeboxRecentFinished,
    TextKey::JukeboxPageCooling,
    TextKey::JukeboxPagePlayingNow,
    TextKey::JukeboxPagePlayedAt,
    TextKey::JukeboxPageAlreadyQueued,
    TextKey::JukeboxPageNotApproved,
    TextKey::JukeboxPageCancelled,
    TextKey::JukeboxPageExpired,
    TextKey::JukeboxPageFailed,
    TextKey::JukeboxPageAutoRefresh,
    TextKey::JukeboxPageUpdateNow,
    TextKey::JukeboxPageRequestAnother,
    TextKey::JukeboxPageYourRequests,
    TextKey::JukeboxPageCodeNumber,
    TextKey::JukeboxRequestPageTheme,
    TextKey::JukeboxRequestPageThemeDefault,
    TextKey::JukeboxBuiltinDefault,
    TextKey::JukeboxCooldownInvalid,
    TextKey::JukeboxInvalid,
    TextKey::JukeboxChanged,
    TextKey::JukeboxSelectAll,
    TextKey::JukeboxCollections,
    TextKey::JukeboxPrepareCollection,
    TextKey::JukeboxChannel,
    TextKey::JukeboxPublish,
    TextKey::JukeboxAutoApproval,
    TextKey::JukeboxOpenViewer,
    TextKey::JukeboxRequests,
    TextKey::JukeboxApprove,
    TextKey::JukeboxReject,
    TextKey::JukeboxPending,
    TextKey::JukeboxAccepted,
    TextKey::JukeboxRejected,
    TextKey::JukeboxQueued,
    TextKey::JukeboxPlayed,
    TextKey::JukeboxCancelled,
    TextKey::JukeboxPublishHint,
    TextKey::JukeboxNoAddon,
    TextKey::JukeboxCodes,
    TextKey::JukeboxAttach,
    TextKey::JukeboxEnableHint,
    TextKey::JukeboxNoEligible,
    TextKey::JukeboxFull,
    TextKey::JukeboxStale,
    TextKey::JukeboxUnavailable,
    TextKey::Addon,
    TextKey::PrimaryFeature,
    TextKey::MovieExtra,
    TextKey::NeedReview,
    TextKey::ReviewRecommended,
    TextKey::PublicationReadiness,
    TextKey::PublicationBlockers,
    TextKey::PublicationActivity,
    TextKey::PublicationJobs,
    TextKey::PublicationEvents,
    TextKey::NoPublicationActivity,
    TextKey::CopyRedactedDiagnostics,
    TextKey::DownloadRedactedDiagnostics,
    TextKey::RedactedDiagnosticsCopied,
    TextKey::PublicationGeneration,
    TextKey::CorrelationId,
    TextKey::TargetPublishedRevision,
    TextKey::RelatedOperation,
    TextKey::FilesystemTransition,
    TextKey::RetryClass,
    TextKey::RecoveryAction,
    TextKey::OperatingSystemErrorCode,
    TextKey::PublicationOutcome,
    TextKey::PublicationExpired,
    TextKey::EventExistingJobAdopted,
    TextKey::EventEnqueued,
    TextKey::EventLeaseWaitStarted,
    TextKey::EventLeaseAcquired,
    TextKey::EventLeaseReclaimed,
    TextKey::EventPhaseAdvanced,
    TextKey::EventChildScanStarted,
    TextKey::EventChildScanCompleted,
    TextKey::EventChildScanFailed,
    TextKey::EventOriginalFailure,
    TextKey::EventRecoveryFailure,
    TextKey::EventRetryScheduled,
    TextKey::EventRecoveryRequested,
    TextKey::EventCompleted,
    TextKey::EventHistoryTruncated,
    TextKey::TriggerAutomaticRefresh,
    TextKey::TriggerOperator,
    TextKey::TriggerRestoreRevision,
    TextKey::TestSource,
    TextKey::TestSourceHelp,
    TextKey::SourceTestQueued,
    TextKey::SourceTestRunning,
    TextKey::SourceTestStale,
    TextKey::SourceAvailable,
    TextKey::SourceUnsupported,
    TextKey::SourceTestFailed,
    TextKey::SourceRevision,
    TextKey::LastSuccessfulPlayoutBuild,
    TextKey::PlayoutRefreshPending,
    TextKey::PlayoutRefreshFailed,
    TextKey::PlayoutSourceCheckPending,
    TextKey::PlayoutSourceCheckFailed,
    TextKey::FirstPageComplete,
    TextKey::ProviderIdentity,
    TextKey::ReturnedFirstPageItems,
    TextKey::ProviderTotalItemCount,
    TextKey::DraftChanges,
    TextKey::ExactDraftDiffHelp,
    TextKey::DraftDiffUnavailable,
    TextKey::MetadataChanges,
    TextKey::ExcludedItems,
    TextKey::Conflicts,
    TextKey::PendingRemovals,
    TextKey::PendingRemovalHelp,
    TextKey::Reappearances,
    TextKey::RemovalCandidates,
    TextKey::ConfirmRemoval,
    TextKey::RemovalConfirmed,
    TextKey::RemovalConfirmationFailed,
    TextKey::RevisionHistory,
    TextKey::RevisionHistoryHelp,
    TextKey::NoRevisionHistory,
    TextKey::Revision,
    TextKey::CompareRevisions,
    TextKey::RestoreRevision,
    TextKey::RestoreRevisionWarning,
    TextKey::RestoreRevisionQueued,
    TextKey::RestoreRevisionFailed,
    TextKey::PublishedItems,
    TextKey::GeneratedPlaylists,
    TextKey::ActiveOrFuturePlayouts,
    TextKey::EffectiveOptions,
    TextKey::Files,
    TextKey::Artifacts,
    TextKey::Added,
    TextKey::Removed,
    TextKey::Changed,
    TextKey::FilesystemPreviousBackedUp,
    TextKey::FilesystemCandidateCommitted,
    TextKey::FilesystemPreviousRestored,
    TextKey::FilesystemProjectionRestored,
    TextKey::FilesystemRevisionVerified,
    TextKey::FilesystemCleanupCompleted,
    TextKey::RetryTransientRecovery,
    TextKey::ErrorFilesystemIo,
    TextKey::ErrorPermissionDenied,
    TextKey::ErrorSharingViolation,
    TextKey::ErrorUnsafeFilesystemState,
    TextKey::ErrorInvalidPublicationMarker,
    TextKey::ErrorPublicationIntegrity,
    TextKey::OutcomePublished,
    TextKey::OutcomeRestoredAfterFailure,
    TextKey::ReviewRecommendations,
    TextKey::OptionalDetails,
    TextKey::DraftSaved,
    TextKey::SavedRevision,
    TextKey::PublishList,
    TextKey::PreparePublication,
    TextKey::ProcessedMediaRequired,
    TextKey::ProcessedMediaQueued,
    TextKey::PreparingProcessedMedia,
    TextKey::PreparingPublication,
    TextKey::Publishing,
    TextKey::PublicationQueued,
    TextKey::RestoringPublication,
    TextKey::Published,
    TextKey::PublishSavedRevisionHelp,
    TextKey::ChangesSavedImmediately,
    TextKey::ReviewItem,
    TextKey::ShowFullDescription,
    TextKey::ShowLess,
    TextKey::ImportAList,
    TextKey::ImportOverview,
    TextKey::AddonContextSelected,
    TextKey::CompletedIn,
    TextKey::NoPublicationBlockers,
    TextKey::BlockerOverviewIncomplete,
    TextKey::BlockerPublicationInProgress,
    TextKey::BlockerRecoveryRequired,
    TextKey::BlockerCollectionTitleMissing,
    TextKey::BlockerInvalidArtwork,
    TextKey::BlockerNoIncludedItems,
    TextKey::BlockerMoviePrimaryCount,
    TextKey::BlockerPlaybackDecisionRequired,
    TextKey::BlockerPlaybackDetailsUnavailable,
    TextKey::BlockerPlaybackDetailsFailed,
    TextKey::BlockerUnavailableWithoutReplacement,
    TextKey::BlockerItemTitleMissing,
    TextKey::BlockerSeasonEpisodeMissing,
    TextKey::BlockerArtistMissing,
    TextKey::PublishUnsavedChanges,
    TextKey::PublicationBlocked,
    TextKey::PublishBlocked,
    TextKey::RetryRecovery,
    TextKey::RestorePreviousRevision,
    TextKey::PublicationPhase,
    TextKey::PublicationAttempts,
    TextKey::LastProgress,
    TextKey::FailureReason,
    TextKey::RestrictedItemsExcluded,
    TextKey::RecoveryQueued,
    TextKey::RecoveryFailed,
    TextKey::PhaseAwaitingLease,
    TextKey::PhaseStaging,
    TextKey::PhaseScanning,
    TextKey::PhaseCommitting,
    TextKey::PhaseRestoringFiles,
    TextKey::PhaseRestoringProjection,
    TextKey::PhaseReconciling,
    TextKey::PhaseVerifying,
    TextKey::PhaseCleaningUp,
    TextKey::PhaseComplete,
    TextKey::InstallLeavesDisabled,
    TextKey::EnableActivatesPermissions,
    TextKey::FirstAired,
    TextKey::LoadItemDetailsAfterPublishing,
    TextKey::LoadItemDetailsHelp,
    TextKey::OverviewOnlyManualDetailsHelp,
    TextKey::PlaybackDetailsQueued,
    TextKey::PublishAgainAfterDetails,
    TextKey::FetchDetails,
    TextKey::DetailsQueued,
    TextKey::DetailsLoading,
    TextKey::RetryDetails,
    TextKey::DetailsComplete,
    TextKey::DetailsSkipped,
    TextKey::FindingProgrammes,
    TextKey::CheckingOverview,
    TextKey::ReadyToReview,
    TextKey::LoadingItemDetails,
    TextKey::WaitingForProvider,
    TextKey::OverviewOnly,
    TextKey::PauseImport,
    TextKey::ResumeImport,
    TextKey::RetryImportNow,
    TextKey::EmptyImportNeedsRetry,
    TextKey::EmptyImportRetryHelp,
    TextKey::CancelImport,
    TextKey::OtherPageItemsAffected,
    TextKey::ElapsedTime,
    TextKey::LastSuccessfulProgress,
    TextKey::EstimatedRemainingTime,
    TextKey::PlaybackBehavior,
    TextKey::UseProviderValue,
    TextKey::FiniteMedia,
    TextKey::LiveSource,
    TextKey::ProviderValueChanged,
    TextKey::ApplyToSelected,
    TextKey::ApplyToAllRemoteStreams,
    TextKey::SelectItem,
    TextKey::NumberEpisodes,
    TextKey::NumberEpisodesHelp,
    TextKey::FirstEpisode,
    TextKey::NumberToAssign,
    TextKey::AllRemaining,
    TextKey::ReplaceExistingEpisodeNumbers,
    TextKey::AutoDetectSeasons,
    TextKey::AutoDetectSeasonsHelp,
    TextKey::MinimumSeasonGapDays,
    TextKey::NumberingStartsAt,
    TextKey::FirstIncludedItem,
    TextKey::StartWithFirstItem,
    TextKey::StartHere,
    TextKey::SaveSeasonEpisode,
    TextKey::BulkEdit,
    TextKey::Scope,
    TextKey::AllItems,
    TextKey::CurrentPage,
    TextKey::ItemsNeedingReview,
    TextKey::KeepCurrentValue,
    TextKey::UndoLastChange,
    TextKey::Undo,
    TextKey::ChangeUndone,
    TextKey::MetadataConflicts,
    TextKey::MetadataConflictsHelp,
    TextKey::PreviousProviderValue,
    TextKey::NewProviderValue,
    TextKey::OperatorValue,
    TextKey::Discovered,
    TextKey::Examined,
    TextKey::ArchivedSkipped,
    TextKey::Emitted,
    TextKey::EditMetadata,
    TextKey::OneTagPerLine,
    TextKey::OriginalTitle,
    TextKey::ReleaseDate,
    TextKey::Year,
    TextKey::SortTitle,
    TextKey::MovieFilesAndExtras,
    TextKey::MovieFilesAndExtrasHelp,
    TextKey::EpisodesMetadataHelp,
    TextKey::MusicVideosMetadataHelp,
    TextKey::OtherVideosMetadataHelp,
    TextKey::SongsMetadataHelp,
    TextKey::ImagesMetadataHelp,
    TextKey::RemoteStreamsMetadataHelp,
    TextKey::CastAndCredits,
    TextKey::OneCreditPerLine,
    TextKey::Poster,
    TextKey::Artwork,
    TextKey::PublishMetadata,
    TextKey::IncludeItem,
    TextKey::IncludeInPublication,
    TextKey::MetadataDraftNotice,
    TextKey::ApplyToAllItemsPrompt,
    TextKey::TelevisionEpisode,
    TextKey::CollectionTypeAuto,
    TextKey::CurrentLibraryType,
    TextKey::CollectionTypeChangeHelp,
    TextKey::NonPlayableItems,
    TextKey::UnknownItems,
    TextKey::PlayableItems,
    TextKey::ApplyToAllItems,
    TextKey::ChangeAddon,
    TextKey::ChangeAddonHelp,
    TextKey::ChangeAddonPrompt,
    TextKey::AddonAutoDetect,
    TextKey::AddonAutoDetected,
    TextKey::AddonMediaListNoAddonForUrl,
    TextKey::DefaultRemoteStreamAddon,
    TextKey::DefaultRemoteStreamAddonHelp,
    TextKey::AddonDetailWait,
    TextKey::MinimumDetailWait,
    TextKey::MaximumDetailWait,
    TextKey::AddonDetailWaitHelp,
    TextKey::AddonDetailWaitInvalid,
    TextKey::Addons,
    TextKey::AddonOverview,
    TextKey::AddonUpdates,
    TextKey::AddonSources,
    TextKey::ManageAddonSources,
    TextKey::AddonSetupRequired,
    TextKey::ConfigureAddon,
    TextKey::ManageAddon,
    TextKey::AllAddonSources,
    TextKey::AddonLocalFile,
    TextKey::AddonDefaults,
    TextKey::AddonJustChanged,
    TextKey::AddonUpdateAvailable,
    TextKey::AddonMoreOptionsFor,
    TextKey::AddonUpdatesAvailable,
    TextKey::AddonInstalled,
    TextKey::AddonInstallTitle,
    TextKey::AddonUpdateTitle,
    TextKey::AddonEnableTitle,
    TextKey::AddonSetupTitle,
    TextKey::AddonManageTitle,
    TextKey::AddonInstallComplete,
    TextKey::AddonLater,
    TextKey::AddonUpdateHelp,
    TextKey::AddonEnableHelp,
    TextKey::AddonSetupHelp,
    TextKey::AddonReviewAgain,
    TextKey::AddonNotFound,
    TextKey::BackToAddons,
    TextKey::AvailableVersion,
    TextKey::BrowseAddons,
    TextKey::CheckForUpdates,
    TextKey::InstallFromFile,
    TextKey::InstallRepositoryFromFile,
    TextKey::License,
    TextKey::UnknownSources,
    TextKey::UnknownSourcesHelp,
    TextKey::Verified,
    TextKey::Unverified,
    TextKey::Sideloaded,
    TextKey::GitCheckout,
    TextKey::FileZipLabel,
    TextKey::FileInstallHelp,
    TextKey::FileReview,
    TextKey::FileTrustDecision,
    TextKey::FileRepoReviewHelp,
    TextKey::FileRepoImported,
    TextKey::FilePackageInstalled,
    TextKey::FileAdvancedGit,
    TextKey::FileGitHelp,
    TextKey::FileCheckoutFolder,
    TextKey::FileRescan,
    TextKey::FileScanned,
    TextKey::FileRemoveSource,
    TextKey::FileRemoveHelp,
    TextKey::FileSourceRemoved,
    TextKey::FileInvalid,
    TextKey::FileMissing,
    TextKey::FileTooLarge,
    TextKey::FileReviewExpired,
    TextKey::FileReviewConflict,
    TextKey::FileUnavailable,
    TextKey::FileReviewBusy,
    TextKey::OfficialSource,
    TextKey::AdoptOfficialSource,
    TextKey::OfficialSourceAdoptHelp,
    TextKey::OfficialLastDownloaded,
    TextKey::OfficialSourceOwnedHelp,
    TextKey::OfficialSourceRemovalHelp,
    TextKey::OfficialSourcePending,
    TextKey::OfficialSourceChanged,
    TextKey::OfficialSourceConflict,
    TextKey::OfficialSourceFailed,
    TextKey::OfficialCatalogBundled,
    TextKey::OfficialCatalogDownloaded,
    TextKey::OfficialAutoLabel,
    TextKey::OfficialAutoHelp,
    TextKey::OfficialLastAttempt,
    TextKey::OfficialLastSuccess,
    TextKey::OfficialNextCheck,
    TextKey::OfficialChecking,
    TextKey::OfficialCheckQueued,
    TextKey::OfficialCheckRequested,
    TextKey::OfficialCheckFailed,
    TextKey::OfflineBundle,
    TextKey::LegacyUnmanaged,
    TextKey::AdoptAddonSource,
    TextKey::LegacyAdoptionHelp,
    TextKey::Enabled,
    TextKey::Disabled,
    TextKey::Source,
    TextKey::Version,
    TextKey::NextVersion,
    TextKey::NoAddonsMatch,
    TextKey::AddonRepositories,
    TextKey::AvailableAddons,
    TextKey::InstalledAddons,
    TextKey::AddRepository,
    TextKey::RepositoryUrl,
    TextKey::PublicSigningKey,
    TextKey::DeploymentManagedRepositories,
    TextKey::LastRefresh,
    TextKey::NeverRefreshed,
    TextKey::ChooseFile,
    TextKey::NoFileSelected,
    TextKey::EditRepository,
    TextKey::OfficialRepositoryProtected,
    TextKey::UnknownSourcesRequired,
    TextKey::NoRepositories,
    TextKey::AddonPackage,
    TextKey::RepositoryPackage,
    TextKey::NoSigningKeyPinned,
    TextKey::Refresh,
    TextKey::Install,
    TextKey::UpdateAddon,
    TextKey::Uninstall,
    TextKey::Configuration,
    TextKey::SecretReference,
    TextKey::EnvironmentVariable,
    TextKey::SecretFile,
    TextKey::Incompatible,
    TextKey::PackageUnavailable,
    TextKey::Official,
    TextKey::ThirdParty,
    TextKey::Permissions,
    TextKey::Capabilities,
    TextKey::Dependencies,
    TextKey::Optional,
    TextKey::MediaReadAccess,
    TextKey::ExternalCommands,
    TextKey::ThirdPartyRepositoryWarning,
    TextKey::AddCustomResolution,
    TextKey::AddBlock,
    TextKey::AddBlockGroup,
    TextKey::AddBlockItem,
    TextKey::AddBlockToTemplate,
    TextKey::AddCollection,
    TextKey::AddContent,
    TextKey::AddFailed,
    TextKey::AddFillerPreset,
    TextKey::AddMultiCollection,
    TextKey::AddPlaylist,
    TextKey::AddPlaylistGroup,
    TextKey::AddPlaylistItem,
    TextKey::AddRerunCollection,
    TextKey::AddTemplate,
    TextKey::AddTemplateGroup,
    TextKey::AddAddonMediaList,
    TextKey::AddToCollection,
    TextKey::AddToEllipsis,
    TextKey::AddToPlaylist,
    TextKey::AddToSchedule,
    TextKey::Actions,
    TextKey::All,
    TextKey::AreYouSureDelete,
    TextKey::Actors,
    TextKey::AlbumArtist,
    TextKey::Apply,
    TextKey::Artist,
    TextKey::ArtistNotFound,
    TextKey::AfterDurationEnd,
    TextKey::AutomaticRefresh,
    TextKey::AddonDeliveryMode,
    TextKey::AddonDeliveryStream,
    TextKey::AddonDeliveryDownloadAhead,
    TextKey::AddonDeliveryNewVideos,
    TextKey::AddonDeliveryHelp,
    TextKey::AddonDeliveryUnavailable,
    TextKey::AddonSelectionInitialReview,
    TextKey::AddonSelectionInitialReviewHelp,
    TextKey::AddonSelectionReviewRequired,
    TextKey::AddonSelectionEvaluatedAt,
    TextKey::AddonSelection,
    TextKey::AddonSelectionHelp,
    TextKey::AddonSelectionEnabled,
    TextKey::AddonSelectionPause,
    TextKey::AddonSelectionAge,
    TextKey::AddonSelectionNewest,
    TextKey::AddonSelectionMinimum,
    TextKey::AddonSelectionMaximum,
    TextKey::AddonSelectionInclude,
    TextKey::AddonSelectionExclude,
    TextKey::AddonSelectionActive,
    TextKey::AddonSelectionArchived,
    TextKey::AddonSelectionPreviewHelp,
    TextKey::AddonSelectionManual,
    TextKey::AddonSelectionBatch,
    TextKey::AddonSelectionBatchHelp,
    TextKey::AddonSelectionBatchInvalid,
    TextKey::AddonSelectionPinned,
    TextKey::AddonSelectionExcluded,
    TextKey::AddonSelectionAutomatic,
    TextKey::AddonSelectionCutoff,
    TextKey::AddonSelectionMissingDate,
    TextKey::AddonSelectionFutureDate,
    TextKey::AddonSelectionTooOld,
    TextKey::AddonSelectionMissingDuration,
    TextKey::AddonSelectionTooShort,
    TextKey::AddonSelectionTooLong,
    TextKey::AddonSelectionTitleNotIncluded,
    TextKey::AddonSelectionTitleExcluded,
    TextKey::AddonSelectionNewestLimit,
    TextKey::AddonSelectionInvalid,
    TextKey::AddonDeliveryCutoff,
    TextKey::AddonDeliveryFreshCutoff,
    TextKey::AdaptiveRefreshUnavailable,
    TextKey::RefreshPublicationPolicy,
    TextKey::RefreshPublicationReview,
    TextKey::RefreshPublicationAutomatic,
    TextKey::RefreshPublicationPolicyHelp,
    TextKey::AutoPublicationHeld,
    TextKey::PreparationProcessRecoveryRequired,
    TextKey::PreparationWorkerUnavailable,
    TextKey::AutoPublicationBaselineUnavailable,
    TextKey::AutoPublicationExistingChanges,
    TextKey::AutoPublicationConflicts,
    TextKey::AutoPublicationRemovals,
    TextKey::AutoPublicationRestricted,
    TextKey::AutoPublicationUnavailable,
    TextKey::AutoPublicationOptionsChanged,
    TextKey::AutoPublicationPreparationFailed,
    TextKey::AutoPublicationConcurrentChange,
    TextKey::RefreshCadenceAdaptive,
    TextKey::RefreshCadenceDaily,
    TextKey::RefreshCadenceWeekly,
    TextKey::RefreshCadenceMonthly,
    TextKey::RefreshCadenceYearly,
    TextKey::RefreshCadenceNever,
    TextKey::LastSuccessfulRefresh,
    TextKey::NextScheduledRefresh,
    TextKey::RefreshRetryAt,
    TextKey::Balanced,
    TextKey::Back,
    TextKey::BackToSettings,
    TextKey::BackToArtists,
    TextKey::BackToCollections,
    TextKey::BackToMovies,
    TextKey::BackToOtherVideos,
    TextKey::BackToTvShows,
    TextKey::BeforeDurationEnd,
    TextKey::BackToTemplates,
    TextKey::Badge,
    TextKey::Block,
    TextKey::BlockGroup,
    TextKey::BlockCannotBeMoved,
    TextKey::BlockCopied,
    TextKey::BlockCreated,
    TextKey::BlockDeleted,
    TextKey::BlockGroupCreated,
    TextKey::BlockGroupDeleted,
    TextKey::BlockGroupName,
    TextKey::BlockGroups,
    TextKey::BlockItem,
    TextKey::BlockItems,
    TextKey::BlockName,
    TextKey::BlockNotFound,
    TextKey::BlockPreviewFailed,
    TextKey::Blocks,
    TextKey::SmartShuffleAfterDurationMinutes,
    TextKey::SmartShuffleAfterItems,
    TextKey::SmartShuffleFilterRules,
    TextKey::SmartShuffleIncludeFiller,
    TextKey::SmartShuffleInheritedBlock,
    TextKey::SmartShuffleInactive,
    TextKey::SmartShuffleOverrideBlock,
    TextKey::SmartShufflePreset,
    TextKey::SharedSpacingPresets,
    TextKey::SharedSpacingHelp,
    TextKey::SmartShuffleScope,
    TextKey::SmartShuffleScopeContentSource,
    TextKey::SmartShuffleScopePlayout,
    TextKey::SmartShuffleScopeScheduleItem,
    TextKey::SmartShuffleValidation,
    TextKey::ContentParent,
    TextKey::BlockToRemove,
    TextKey::BlockWillNotFit,
    TextKey::Cancel,
    TextKey::Clear,
    TextKey::Available,
    TextKey::UnknownAvailability,
    TextKey::LocalReplacement,
    TextKey::NoReplacement,
    TextKey::InvalidReplacement,
    TextKey::Channels,
    TextKey::ChannelsDescription,
    TextKey::Close,
    TextKey::Collections,
    TextKey::CollectionDeleted,
    TextKey::CollectionSaved,
    TextKey::SaveCollection,
    TextKey::ComponentGallery,
    TextKey::ComputingPreview,
    TextKey::Confirm,
    TextKey::ConfirmDelete,
    TextKey::CommentaryTracks,
    TextKey::Content,
    TextKey::ContentVariantAcoustic,
    TextKey::ContentVariantAlternateVersion,
    TextKey::ContentVariantBehindTheScenes,
    TextKey::ContentVariantDeletedScene,
    TextKey::ContentVariantDirectorsCut,
    TextKey::ContentVariantExtended,
    TextKey::ContentVariantExtra,
    TextKey::ContentVariantFeaturette,
    TextKey::ContentVariantInterview,
    TextKey::ContentVariantLive,
    TextKey::ContentVariantOfficialVideo,
    TextKey::ContentVariantOther,
    TextKey::ContentVariantRemaster,
    TextKey::ContentVariantRemix,
    TextKey::ContentVariantScene,
    TextKey::ContentVariantSearchHelp,
    TextKey::ContentVariantShort,
    TextKey::ContentVariantSpecialFeatures,
    TextKey::ContentVariantTrailer,
    TextKey::ContentVariantUnplugged,
    TextKey::ContentVariantVersions,
    TextKey::ContentRatings,
    TextKey::CustomResolutionHeight,
    TextKey::CustomResolutionWidth,
    TextKey::CustomResolutions,
    TextKey::Dark,
    TextKey::DaysToBuild,
    TextKey::AddBreakContent,
    TextKey::AddDeco,
    TextKey::AddDecoGroup,
    TextKey::AddDecoTemplate,
    TextKey::AddDecoTemplateGroup,
    TextKey::AtChapterMarkers,
    TextKey::BackToDecos,
    TextKey::BackToDecoTemplates,
    TextKey::BetweenBlockItems,
    TextKey::BlockFinish,
    TextKey::BlockStart,
    TextKey::BreakContent,
    TextKey::BreakContentBody,
    TextKey::BreakContentItem,
    TextKey::BreakContentMode,
    TextKey::DeadAirFallback,
    TextKey::DeadAirFallbackBody,
    TextKey::DeadAirFallbackCollectionType,
    TextKey::DeadAirFallbackMode,
    TextKey::Deco,
    TextKey::DecoCannotBeAdded,
    TextKey::DecoCannotBeMoved,
    TextKey::DecoCreated,
    TextKey::DecoDeleted,
    TextKey::DecoGroup,
    TextKey::DecoGroupCreated,
    TextKey::DecoGroupDeleted,
    TextKey::DecoGroupName,
    TextKey::DecoGroups,
    TextKey::DecoName,
    TextKey::DecoNotFound,
    TextKey::DecoSaved,
    TextKey::Decos,
    TextKey::DecoTemplate,
    TextKey::DecoTemplateCreated,
    TextKey::DecoTemplateDeleted,
    TextKey::DecoTemplateGroup,
    TextKey::DecoTemplateGroupCreated,
    TextKey::DecoTemplateGroupDeleted,
    TextKey::DecoTemplateGroupName,
    TextKey::DecoTemplateGroups,
    TextKey::DecoTemplateName,
    TextKey::DecoTemplateNotFound,
    TextKey::DecoTemplateSaved,
    TextKey::AddDecoToTemplate,
    TextKey::DecoToRemove,
    TextKey::DecoTemplates,
    TextKey::DefaultFiller,
    TextKey::DefaultFillerBody,
    TextKey::DefaultFillerCollectionType,
    TextKey::DefaultFillerMode,
    TextKey::DefaultFfmpegProfile,
    TextKey::DefaultFfmpegProfileHelp,
    TextKey::DefaultMinimumLogLevel,
    TextKey::DefaultMpegTsScript,
    TextKey::DefaultMpegTsScriptHelp,
    TextKey::BuiltInMpegTsWrapper,
    TextKey::Decorations,
    TextKey::Debug,
    TextKey::Delete,
    TextKey::DeleteAll,
    TextKey::DeleteBlock,
    TextKey::DeleteBlockGroup,
    TextKey::DeleteCustomResolution,
    TextKey::DeleteCollection,
    TextKey::DeleteDeco,
    TextKey::DeleteDecoGroup,
    TextKey::DeleteDecoTemplate,
    TextKey::DeleteDecoTemplateGroup,
    TextKey::DeleteFillerPreset,
    TextKey::DeleteMultiCollection,
    TextKey::DeletePlaylist,
    TextKey::DeletePlaylistGroup,
    TextKey::DeleteRerunCollection,
    TextKey::DeleteTemplate,
    TextKey::DeleteTemplateGroup,
    TextKey::DeleteAddonMediaList,
    TextKey::Disable,
    TextKey::DisabledCollectionsAlreadyPresent,
    TextKey::EmptyTrash,
    TextKey::ExtractEmbeddedSubtitles,
    TextKey::ErasedPlayoutItemsAndHistory,
    TextKey::EraseFailed,
    TextKey::EraseItemsAndHistory,
    TextKey::ErasePlayoutItemsAndHistoryConfirm,
    TextKey::Episode,
    TextKey::FanArt,
    TextKey::Ffmpeg,
    TextKey::FileNotFound,
    TextKey::Finish,
    TextKey::Fatal,
    TextKey::FfmpegPath,
    TextKey::FfmpegPathHelp,
    TextKey::FfmpegProfiles,
    TextKey::FfprobePath,
    TextKey::FfprobePathHelp,
    TextKey::FillerPreset,
    TextKey::FillerPresetActionFailed,
    TextKey::FillerPresetCouldNotBeSaved,
    TextKey::FillerPresetDeleted,
    TextKey::FillerPresetExpressionHelp,
    TextKey::FillerPresetSaved,
    TextKey::FillerPresets,
    TextKey::Flags,
    TextKey::GlobalFallbackFiller,
    TextKey::GlobalWatermark,
    TextKey::LocalLibraryNotFound,
    TextKey::NewLocalLibrary,
    TextKey::NewChannel,
    TextKey::HealthDatabaseMigration,
    TextKey::HealthDatabaseMigrationChecksum,
    TextKey::HealthDowngrade,
    TextKey::HealthDynamicText,
    TextKey::HealthEmptySchedule,
    TextKey::HealthEpisodeMetadata,
    TextKey::HealthFfmpegCapabilities,
    TextKey::HealthFfmpegReports,
    TextKey::HealthFfmpegVersion,
    TextKey::HealthHardwareGraph,
    TextKey::HealthJukeboxRequests,
    TextKey::HealthLocalTv,
    TextKey::HealthMirrorChannels,
    TextKey::HealthMovieMetadata,
    TextKey::HealthPinnedStreams,
    TextKey::HealthProviderConnectivity,
    TextKey::HealthRemoteAddonReadiness,
    TextKey::HealthRemoteScheduleCompatibility,
    TextKey::HealthSearchProjection,
    TextKey::HealthSourceOrientation,
    TextKey::HealthSqliteDefaults,
    TextKey::HealthTsduck,
    TextKey::HealthVaapiDevice,
    TextKey::HealthZeroDuration,
    TextKey::HealthSqliteDefaultsOk,
    TextKey::HealthSearchProjectionOk,
    TextKey::TroubleshootingSettingsFor,
    TextKey::TeletextDiagnosticCandidate,
    TextKey::TeletextDiagnosticInvocation,
    TextKey::TeletextOpenPage,
    TextKey::GoHome,
    TextKey::HdHomeRun,
    TextKey::HealthChecks,
    TextKey::Height,
    TextKey::Information,
    TextKey::HlsDirectOutputFormat,
    TextKey::HlsSegmenterIdleTimeout,
    TextKey::HlsSegmenterIdleTimeoutHelp,
    TextKey::HlsSegmenterInitialSegmentCount,
    TextKey::HlsSegmenterInitialSegmentCountHelp,
    TextKey::SetupTitle,
    TextKey::SetupWelcome,
    TextKey::SetupResume,
    TextKey::SetupReturn,
    TextKey::SetupInstallation,
    TextKey::SetupConfigure,
    TextKey::SetupNew,
    TextKey::SetupNewHint,
    TextKey::SetupFolder,
    TextKey::SetupRemote,
    TextKey::SetupRemoteHint,
    TextKey::SetupImport,
    TextKey::SetupImportHint,
    TextKey::SetupImportHelp,
    TextKey::SetupRestore,
    TextKey::SetupRestoreHint,
    TextKey::SetupStop,
    TextKey::SetupCopy,
    TextKey::SetupRestart,
    TextKey::SetupLoadFailed,
    TextKey::SetupBegin,
    TextKey::SetupSkip,
    TextKey::SetupScan,
    TextKey::SetupChanged,
    TextKey::SetupInvalid,
    TextKey::SetupScanFailed,
    TextKey::SetupSaveFailed,
    TextKey::SetupOpen,
    TextKey::SetupProfile,
    TextKey::SetupProfileDefault,
    TextKey::SetupProfileCustom,
    TextKey::SetupProfilePortable,
    TextKey::SetupProfileCheck,
    TextKey::SetupProfileFound,
    TextKey::SetupProfileEmpty,
    TextKey::SetupProfileFixed,
    TextKey::SetupProfileUse,
    TextKey::SetupProfileCreate,
    TextKey::SetupProfileReplace,
    TextKey::SetupProfileConfirm,
    TextKey::SetupProfileRestart,
    TextKey::SetupProfilePending,
    TextKey::SetupProfileInvalid,
    TextKey::SetupProfileChanged,
    TextKey::SetupProfileUnavailable,
    TextKey::SetupProviderScript,
    TextKey::SetupFinish,
    TextKey::HomeRunning,
    TextKey::ReleaseNotes,
    TextKey::FullChangelog,
    TextKey::HttpMinimumLogLevel,
    TextKey::Id,
    TextKey::Images,
    TextKey::ImageFolderDurations,
    TextKey::ImageDurationHelp,
    TextKey::ImageDurationSaved,
    TextKey::Item,
    TextKey::ItemActions,
    TextKey::ItemType,
    TextKey::Items,
    TextKey::Language,
    TextKey::Languages,
    TextKey::MusicLabels,
    TextKey::LeaveEmptyToAutoDetect,
    TextKey::Libraries,
    TextKey::LibraryRefreshInterval,
    TextKey::Light,
    TextKey::Lists,
    TextKey::Loading,
    TextKey::LoadingMembers,
    TextKey::Local,
    TextKey::Logging,
    TextKey::LogRotation,
    TextKey::LogEventsPerFile,
    TextKey::LogEventsPerFileHelp,
    TextKey::LogRetainedFiles,
    TextKey::LogRetainedFilesHelp,
    TextKey::InvalidLogRotationLimits,
    TextKey::M3u,
    TextKey::Media,
    TextKey::MediaInfo,
    TextKey::MediaSources,
    TextKey::Movie,
    TextKey::MovieNotFound,
    TextKey::Movies,
    TextKey::MusicVideo,
    TextKey::MultiCollections,
    TextKey::ManualCollections,
    TextKey::MatchFailed,
    TextKey::MatchStatus,
    TextKey::MatchAddonMediaListItems,
    TextKey::Members,
    TextKey::Merge,
    TextKey::MultiCollection,
    TextKey::MultiCollectionDeleted,
    TextKey::MultiCollectionItems,
    TextKey::MultiCollectionNameRequired,
    TextKey::MultiCollectionNameTooLong,
    TextKey::MultiCollectionSaved,
    TextKey::Music,
    TextKey::Name,
    TextKey::NameRequired,
    TextKey::Networks,
    TextKey::NewCollection,
    TextKey::NewCollectionTitle,
    TextKey::NewFillerPreset,
    TextKey::NewMultiCollection,
    TextKey::NewTemplateGroup,
    TextKey::NewTemplateName,
    TextKey::NextPage,
    TextKey::Next24Hours,
    TextKey::NoFillerPresets,
    TextKey::NoBlockItems,
    TextKey::NoItems,
    TextKey::NoItemsToDisplay,
    TextKey::NoAddonMediaListsYet,
    TextKey::No,
    TextKey::NoCollections,
    TextKey::NoDecosFound,
    TextKey::NoDecoTemplatesFound,
    TextKey::NoMembers,
    TextKey::NoMultiCollections,
    TextKey::NoRerunCollections,
    TextKey::NoRerunCollectionsHelp,
    TextKey::EmptyListTitle,
    TextKey::EmptyListHelp,
    TextKey::DateNotation,
    TextKey::TimeNotation,
    TextKey::FollowLanguage,
    TextKey::DateNotationDmy,
    TextKey::DateNotationMdy,
    TextKey::DateNotationYmd,
    TextKey::TimeNotation24h,
    TextKey::TimeNotation12h,
    TextKey::DateTimeNotationHelp,
    TextKey::NoTemplatesFound,
    TextKey::NotFound,
    TextKey::OtherVideo,
    TextKey::OtherVideoNotFound,
    TextKey::OtherVideos,
    TextKey::OpenBrowser,
    TextKey::Playout,
    TextKey::PlayoutItemsAndHistory,
    TextKey::PlayoutNotFound,
    TextKey::Playouts,
    TextKey::PlayAll,
    TextKey::Playlist,
    TextKey::PlaylistAdded,
    TextKey::PlaylistDeleted,
    TextKey::PlaylistGroup,
    TextKey::PlaylistGroupAdded,
    TextKey::PlaylistGroupDeleted,
    TextKey::PlaylistGroupName,
    TextKey::PlaylistGroups,
    TextKey::PlaylistItem,
    TextKey::PlaylistItems,
    TextKey::PlaylistName,
    TextKey::PlaylistNotFound,
    TextKey::PlaylistPlayoutPreview,
    TextKey::PlaylistPreviewEmpty,
    TextKey::Playlists,
    TextKey::ProbeForInterlacedFrames,
    TextKey::PreferredAudioLanguage,
    TextKey::DefaultSubtitleLanguage,
    TextKey::FallbackSubtitleLanguage,
    TextKey::OriginalLanguageOption,
    TextKey::UndefinedLanguageOption,
    TextKey::Previous24Hours,
    TextKey::PreviousPage,
    TextKey::RerunCollections,
    TextKey::RerunCollection,
    TextKey::RerunCollectionActionFailed,
    TextKey::RerunCollectionDeleted,
    TextKey::RerunCollectionNameRequired,
    TextKey::RerunCollectionSaved,
    TextKey::RerunPlaybackOrder,
    TextKey::RemoteStreams,
    TextKey::RemoteStream,
    TextKey::PublishedOptions,
    TextKey::PlaybackHealth,
    TextKey::Configure,
    TextKey::Watch,
    TextKey::RemoteStreamPlaylists,
    TextKey::PlaylistUrl,
    TextKey::Extractor,
    TextKey::DestinationFolder,
    TextKey::SyncInterval,
    TextKey::MaxItems,
    TextKey::RemovedEntries,
    TextKey::CreateOrderedPlaylist,
    TextKey::SyncNow,
    TextKey::LastSync,
    TextKey::NeverSynced,
    TextKey::ManagedManifestReadOnly,
    TextKey::Truncated,
    TextKey::MissingDuration,
    TextKey::Orphaned,
    TextKey::Materialized,
    TextKey::State,
    TextKey::Upstream,
    TextKey::NewestFirst,
    TextKey::Keep,
    TextKey::ResetChannels,
    TextKey::RowsPerPage,
    TextKey::SaveSettings,
    TextKey::Save,
    TextKey::SaveMultiCollection,
    TextKey::SavePlaylist,
    TextKey::SaveTroubleshootingReportsToDisk,
    TextKey::SaveAsSmartCollection,
    TextKey::SearchQueryRequired,
    TextKey::Scanner,
    TextKey::ScanningMinimumLogLevel,
    TextKey::Scheduling,
    TextKey::SchedulingMinimumLogLevel,
    TextKey::StartWithWindows,
    TextKey::StartWithWindowsHelp,
    TextKey::Schedules,
    TextKey::AddSchedule,
    TextKey::AddScheduleItem,
    TextKey::AddSmartCollection,
    TextKey::Album,
    TextKey::Chronological,
    TextKey::CollectionSize,
    TextKey::CollectionType,
    TextKey::Count,
    TextKey::CopySchedule,
    TextKey::CopyScheduleItem,
    TextKey::CustomTitle,
    TextKey::DeleteSchedule,
    TextKey::DeleteScheduleItem,
    TextKey::DeleteSmartCollection,
    TextKey::DetailRowsPerPage,
    TextKey::Director,
    TextKey::Directors,
    TextKey::DiscardToFillAttempts,
    TextKey::Duration,
    TextKey::Dynamic,
    TextKey::EditProperties,
    TextKey::EditScheduleItems,
    TextKey::EditSmartCollection,
    TextKey::EnterNameForNewSchedule,
    TextKey::Fixed,
    TextKey::FixedStartTimeBehavior,
    TextKey::Flood,
    TextKey::Flexible,
    TextKey::FlexibleStartSoonAsPossible,
    TextKey::FlexibleStartSoonAsPossibleAfterStartTime,
    TextKey::FillWithGroupMode,
    TextKey::GraphicsElements,
    TextKey::AddGraphicsElement,
    TextKey::DrawtextRendererOption,
    TextKey::DrawtextSettings,
    TextKey::GraphicsMetadataRefreshSeconds,
    TextKey::GraphicsMetadataRefreshHelp,
    TextKey::GraphicsMetadataRefreshBounds,
    TextKey::ProgrammeTemplateHelp,
    TextKey::GraphicsItemVariables,
    TextKey::GraphicsItemVariablesHelp,
    TextKey::GraphicsContextPreview,
    TextKey::GraphicsContextPreviewHelp,
    TextKey::GraphicsPreviewTimeHelp,
    TextKey::GraphicsPreviewSavedHelp,
    TextKey::GraphicsPreviewAmbiguous,
    TextKey::GraphicsItemVariablesInvalid,
    TextKey::DrawvgRendererOption,
    TextKey::EditGraphicsElement,
    TextKey::FontFile,
    TextKey::FontFileOptionalHelp,
    TextKey::GraphicsElement,
    TextKey::GraphicsElementConfigInvalid,
    TextKey::GraphicsElementKindImage,
    TextKey::GraphicsElementKindMotion,
    TextKey::GraphicsElementKindScript,
    TextKey::GraphicsElementKindSubtitle,
    TextKey::GraphicsElementKindText,
    TextKey::GraphicsElementNameTooLong,
    TextKey::GraphicsElementNotEditable,
    TextKey::GraphicsElementNotFound,
    TextKey::GraphicsElementNotText,
    TextKey::GraphicsElementSaved,
    TextKey::GraphicsElementSaveFailed,
    TextKey::GraphicsElementType,
    TextKey::GraphicsExistingDrawvgHelp,
    TextKey::GraphicsStreamRestartHelp,
    TextKey::NoGraphicsElements,
    TextKey::RefreshPeriodBounds,
    TextKey::RefreshPeriodMilliseconds,
    TextKey::ReloadFrameInterval,
    TextKey::ReloadFrameIntervalBounds,
    TextKey::Renderer,
    TextKey::SaveGraphicsElement,
    TextKey::TextTemplate,
    TextKey::TextTemplateRequired,
    TextKey::TextTemplateTooLong,
    TextKey::GraphicsElementsMode,
    TextKey::GraphicsIds,
    TextKey::Genres,
    TextKey::GroupName,
    TextKey::GroupMultiPartEpisodesHelp,
    TextKey::GuideMode,
    TextKey::KeepMultiPartEpisodesTogether,
    TextKey::Marathon,
    TextKey::MarathonBatchSize,
    TextKey::MarathonBatchSizeHelp,
    TextKey::MarathonGroupBy,
    TextKey::MarathonShuffleGroups,
    TextKey::MarathonShuffleItems,
    TextKey::MidRollFiller,
    TextKey::MidRoll,
    TextKey::MoveDown,
    TextKey::MoveUp,
    TextKey::ReorderPlaylistItem,
    TextKey::MultiEpisodeGroupSize,
    TextKey::MultiEpisodeShuffle,
    TextKey::Multiple,
    TextKey::MultipleCount,
    TextKey::MultipleCountHelp,
    TextKey::MultipleMode,
    TextKey::NewScheduleName,
    TextKey::NewSmartCollection,
    TextKey::NoScheduleItems,
    TextKey::NoSchedules,
    TextKey::Normal,
    TextKey::Offline,
    TextKey::One,
    TextKey::OrderedGroups,
    TextKey::Playback,
    TextKey::PlaybackOrder,
    TextKey::PlaybackOrderUpdateFailed,
    TextKey::PlaybackOrderUpdated,
    TextKey::PlaylistItemSize,
    TextKey::PlayoutDurationHours,
    TextKey::PlayoutDurationMinutes,
    TextKey::PostRollFiller,
    TextKey::PostRoll,
    TextKey::PreRollFiller,
    TextKey::PreRoll,
    TextKey::Random,
    TextKey::RandomCount,
    TextKey::RandomRotation,
    TextKey::RemainingDurationHelp,
    TextKey::RandomStartPoint,
    TextKey::RemoveFailed,
    TextKey::RemovedFromCollection,
    TextKey::RemoveFromCollection,
    TextKey::Rename,
    TextKey::RenameFailed,
    TextKey::ReorderFailed,
    TextKey::RerunFirstRun,
    TextKey::RerunRerun,
    TextKey::ReadOnlyTwentyFourHourPlayoutView,
    TextKey::SaveSchedule,
    TextKey::SaveScheduleItems,
    TextKey::ScheduleSaveDeferred,
    TextKey::ScheduleSaveAndRefresh,
    TextKey::ScheduleDeferredHelp,
    TextKey::ScheduleDeferredPending,
    TextKey::ScheduleDeferredApplied,
    TextKey::ScheduleDeferredBoundary,
    TextKey::ScheduleDeferredLastBuild,
    TextKey::ScheduleDeferredBuildSucceeded,
    TextKey::ScheduleDeferredSaved,
    TextKey::ScheduleDeferredIncompatible,
    TextKey::ScheduleDeferredBusy,
    TextKey::ScheduleDeferredInvalidTimeline,
    TextKey::SaveSmartCollection,
    TextKey::Schedule,
    TextKey::ScheduleActionFailed,
    TextKey::ScheduleAsGroup,
    TextKey::ScheduleKind,
    TextKey::ScheduleKindBlock,
    TextKey::ScheduleKindClassic,
    TextKey::ScheduleKindExternalJson,
    TextKey::ScheduleKindScripted,
    TextKey::ScheduleKindSequential,
    TextKey::SchedulingContext,
    TextKey::ScheduleItem,
    TextKey::ScheduleItemActionFailed,
    TextKey::ScheduleItemFiller,
    TextKey::ScheduleItemFillerHelp,
    TextKey::ScheduleItemOverrides,
    TextKey::ScheduleItems,
    TextKey::ScheduleNotFound,
    TextKey::ScheduleSaveFailed,
    TextKey::SearchForDecos,
    TextKey::SearchForDecoTemplates,
    TextKey::SearchForSchedules,
    TextKey::SearchForManualCollections,
    TextKey::SearchForRerunCollections,
    TextKey::SearchForSmartCollections,
    TextKey::SearchForTemplates,
    TextKey::SearchForBlocks,
    TextKey::SearchForMultiCollections,
    TextKey::SearchQuery,
    TextKey::BlockSearchQueryPlaceholder,
    TextKey::SearchTitle,
    TextKey::SearchTitleDisplay,
    TextKey::SearchSmartCollection,
    TextKey::Season,
    TextKey::SeasonEpisode,
    TextKey::Unnumbered,
    TextKey::SeasonNotFound,
    TextKey::Select,
    TextKey::SelectCollection,
    TextKey::SelectGroupForNewTemplate,
    TextKey::SelectScheduleItemPrompt,
    TextKey::SelectSchedule,
    TextKey::SelectSmartCollection,
    TextKey::Shuffle,
    TextKey::ShuffleInOrder,
    TextKey::ShuffleScheduleItems,
    TextKey::ShuffleScheduleItemsHelp,
    TextKey::SimilarityRules,
    TextKey::SmartShuffle,
    TextKey::ShuffledGroups,
    TextKey::Show,
    TextKey::ShowNotFound,
    TextKey::Shows,
    TextKey::Start,
    TextKey::StartTime,
    TextKey::StartTimeOnOrAfter,
    TextKey::StartType,
    TextKey::Strict,
    TextKey::StrictAlwaysWaitExactStartTime,
    TextKey::StrictWaitExactStartTime,
    TextKey::SavedDecos,
    TextKey::SavedDecoTemplates,
    TextKey::TailFiller,
    TextKey::TailMode,
    TextKey::Tail,
    TextKey::TelevisionSeason,
    TextKey::TelevisionShow,
    TextKey::TreatCollectionsAsShows,
    TextKey::TreatCollectionsAsShowsHelp,
    TextKey::Type,
    TextKey::TypeToSearch,
    TextKey::Search,
    TextKey::Filters,
    TextKey::ActiveFilters,
    TextKey::ClearFilters,
    TextKey::CreateSmartCollection,
    TextKey::FromYear,
    TextKey::ToYear,
    TextKey::CollectionComposer,
    TextKey::CollectionDetails,
    TextKey::Rules,
    TextKey::Overview,
    TextKey::MatchAll,
    TextKey::MatchAllHelp,
    TextKey::MatchAny,
    TextKey::MatchAnyHelp,
    TextKey::ExcludeAny,
    TextKey::ExcludeAnyHelp,
    TextKey::AddRule,
    TextKey::EditRule,
    TextKey::RemoveRule,
    TextKey::RuleField,
    TextKey::Genre,
    TextKey::Studio,
    TextKey::Network,
    TextKey::Actor,
    TextKey::Writer,
    TextKey::SubtitleLanguage,
    TextKey::ShowTitle,
    TextKey::ContentKindLabel,
    TextKey::SubKindLabel,
    TextKey::HasCommentary,
    TextKey::AllFields,
    TextKey::MatchType,
    TextKey::MatchValue,
    TextKey::TextContains,
    TextKey::ExactPhrase,
    TextKey::Wildcard,
    TextKey::Fuzzy,
    TextKey::Range,
    TextKey::RangeStart,
    TextKey::RangeEnd,
    TextKey::NestedGroup,
    TextKey::NestedGroupHelp,
    TextKey::AddNestedGroup,
    TextKey::EditNestedGroup,
    TextKey::BackToRules,
    TextKey::BackToSearch,
    TextKey::CanonicalQuery,
    TextKey::CanonicalQueryHelp,
    TextKey::LivePreview,
    TextKey::MatchingItems,
    TextKey::QueryValid,
    TextKey::QueryInvalid,
    TextKey::SearchRuleValueRequired,
    TextKey::SearchGroupRequired,
    TextKey::SearchWildcardRequired,
    TextKey::SavedSearches,
    TextKey::SavedSearchName,
    TextKey::SavedSearchHelp,
    TextKey::ChooseSavedSearch,
    TextKey::LoadSavedSearch,
    TextKey::SaveSavedSearch,
    TextKey::UpdateSavedSearch,
    TextKey::NewSavedSearch,
    TextKey::DeleteSavedSearch,
    TextKey::SavedSearchSaved,
    TextKey::SavedSearchDeleted,
    TextKey::SavedSearchLoaded,
    TextKey::SavedSearchNameRequired,
    TextKey::SavedSearchNameTooLong,
    TextKey::SavedSearchNameUnique,
    TextKey::NoSavedSearches,
    TextKey::RefreshPreview,
    TextKey::NoRules,
    TextKey::SearchFiltersHelp,
    TextKey::SearchMedia,
    TextKey::SearchMoviesOrShows,
    TextKey::SearchAddonMediaList,
    TextKey::SearchingMinimumLogLevel,
    TextKey::Settings,
    TextKey::SettingsSaveFailed,
    TextKey::ShowMediaInfo,
    TextKey::ScriptedScheduleTimeout,
    TextKey::SkipMissingItems,
    TextKey::SkipMissingItemsHelp,
    TextKey::SmartCollections,
    TextKey::SmartCollection,
    TextKey::SmartCollectionDeleted,
    TextKey::SmartCollectionQueryPlaceholder,
    TextKey::SmartCollectionSaved,
    TextKey::SaveAddonMediaList,
    TextKey::Songs,
    TextKey::SplitTimeEvenly,
    TextKey::StreamingMinimumLogLevel,
    TextKey::Studios,
    TextKey::Support,
    TextKey::Template,
    TextKey::TemplateCopied,
    TextKey::TemplateCreated,
    TextKey::TemplateDeleted,
    TextKey::TemplateGroup,
    TextKey::TemplateGroupCreated,
    TextKey::TemplateGroupDeleted,
    TextKey::TemplateGroupName,
    TextKey::TemplateGroups,
    TextKey::TemplateName,
    TextKey::TemplateNotFound,
    TextKey::Templates,
    TextKey::Theme,
    TextKey::ThisActionCannotBeUndone,
    TextKey::ThisCollectionHasNoItemsYet,
    TextKey::Thumbnail,
    TextKey::Title,
    TextKey::ToggleNavigation,
    TextKey::TotalDurationHelp,
    TextKey::TotalPointsHelp,
    TextKey::TotalProgressHelp,
    TextKey::AddonMediaList,
    TextKey::AddonMediaListActionFailed,
    TextKey::AddonMediaListAdded,
    TextKey::AddonMediaListDeleted,
    TextKey::AddonMediaListMatched,
    TextKey::AddonMediaListNotFound,
    TextKey::AddonMediaListSaveFailed,
    TextKey::AddonMediaListSaved,
    TextKey::AddonMediaLists,
    TextKey::AddonToolMaintenance,
    TextKey::AddonToolMaintenanceNone,
    TextKey::AddonToolUpdatePermission,
    TextKey::AddonToolMaintenanceQueued,
    TextKey::AddonToolMaintenanceRunning,
    TextKey::AddonToolMaintenanceWaiting,
    TextKey::AddonToolUpdated,
    TextKey::AddonToolAlreadyCurrent,
    TextKey::AddonToolManualUpdate,
    TextKey::AddonToolManualHelp,
    TextKey::AddonToolFailedHelp,
    TextKey::AddonToolUpdateFailedStale,
    TextKey::AddonToolUpdateVersions,
    TextKey::AddonToolVersionHelp,
    TextKey::AddonToolUnavailableHelp,
    TextKey::AddonToolBusyHelp,
    TextKey::AddonToolCleanupHelp,
    TextKey::AddonListDiskWarnings,
    TextKey::AddonListDiskWarningGb,
    TextKey::AddonListsCombinedDiskWarningGb,
    TextKey::AddonListDiskWarningHelp,
    TextKey::AddonListDiskWarningFailed,
    TextKey::PlaybackDataAccessTitle,
    TextKey::LegacyMpegTsCapacityBrief,
    TextKey::LegacyMpegTsCapacityHelp,
    TextKey::ScanWorkerTitle,
    TextKey::ScanWorkerUnavailableBrief,
    TextKey::ScanWorkerUnavailableHelp,
    TextKey::TeletextDecoderTitle,
    TextKey::TeletextBroadcastCheck,
    TextKey::TeletextStatusNotLive,
    TextKey::TeletextStatusLive,
    TextKey::TeletextStatusPublished,
    TextKey::TeletextStatusUnpublished,
    TextKey::TeletextStatusNoSource,
    TextKey::TeletextStatusRouteBlocked,
    TextKey::TeletextStatusFailed,
    TextKey::TeletextStatusNotPublished,
    TextKey::TeletextStatusPendingDetail,
    TextKey::TeletextStatusLiveDetail,
    TextKey::TeletextStatusPublishedIdle,
    TextKey::TeletextPageSetTitle,
    TextKey::TeletextPageSetHelp,
    TextKey::TeletextPageSetEmpty,
    TextKey::TeletextPageSetEmptyHelp,
    TextKey::TeletextPageSetPages,
    TextKey::TeletextPageSetSource,
    TextKey::TeletextPageSetStatus,
    TextKey::TeletextPageSetAddon,
    TextKey::TeletextPageSetRangeUnknown,
    TextKey::TeletextPageSetStart,
    TextKey::TeletextSourceOn,
    TextKey::TeletextSourceOff,
    TextKey::TeletextSourceDisabled,
    TextKey::TeletextSourceMissing,
    TextKey::TeletextSourceNeedsAttention,
    TextKey::TeletextSourceHelp,
    TextKey::TeletextSourceUnavailableHelp,
    TextKey::TeletextSourceFixAddon,
    TextKey::TeletextSourceEnable,
    TextKey::TeletextSourceEnableHelp,
    TextKey::TeletextSourceSettings,
    TextKey::TeletextGuideSetup,
    TextKey::TeletextGuideRepair,
    TextKey::TeletextGuideRepairHelp,
    TextKey::TeletextGuidePreviewAction,
    TextKey::TeletextGuidePublish,
    TextKey::TeletextGuidePublished,
    TextKey::TeletextGuideAdvanced,
    TextKey::TeletextSourceAdvanced,
    TextKey::TeletextSettingSource,
    TextKey::TeletextSettingDefault,
    TextKey::TeletextSettingCustom,
    TextKey::TeletextGuideSourceTitle,
    TextKey::TeletextGuideSourceHelp,
    TextKey::TeletextGuideSourceSummary,
    TextKey::TeletextGuideSourceNone,
    TextKey::TeletextCustomPagesTitle,
    TextKey::TeletextCustomPagesNone,
    TextKey::TeletextCustomPagesHelp,
    TextKey::TeletextCustomPagesEmpty,
    TextKey::TeletextPublishTitle,
    TextKey::TeletextPublishHelp,
    TextKey::TeletextPublishAdvanced,
    TextKey::TeletextStepCheck,
    TextKey::TeletextStepPreview,
    TextKey::TeletextStepPublish,
    TextKey::TeletextCheckTechnical,
    TextKey::TeletextCheckTechnicalHelp,
    TextKey::TeletextScriptNotice,
    TextKey::TeletextChannelTitle,
    TextKey::TeletextChannelBaseHelp,
    TextKey::TeletextChannelEmpty,
    TextKey::TeletextChannelProfiles,
    TextKey::TeletextProfileCreate,
    TextKey::TeletextProfileSave,
    TextKey::TeletextProfileName,
    TextKey::TeletextProfileSharedHelp,
    TextKey::TeletextBindingProfile,
    TextKey::TeletextBindingSave,
    TextKey::TeletextBindingOff,
    TextKey::TeletextBindingNone,
    TextKey::TeletextProfileInheritHelp,
    TextKey::TeletextProfileOverride,
    TextKey::TeletextProfileValue,
    TextKey::TeletextProfileReference,
    TextKey::TeletextProfileConfigured,
    TextKey::TeletextProfileMissingInstallation,
    TextKey::TeletextProfileDisabledInstallation,
    TextKey::TeletextProfileIncompatibleInstallation,
    TextKey::TeletextProfileInvalidSettings,
    TextKey::TeletextProfileDeleted,
    TextKey::TeletextProfileStaleInstallation,
    TextKey::TeletextAdminConflict,
    TextKey::TeletextAdminInvalid,
    TextKey::TeletextAdminUnavailable,
    TextKey::TeletextAdminSaved,
    TextKey::TeletextAdminWrongAddon,
    TextKey::TeletextAdminLimit,
    TextKey::TeletextProfileRedacted,
    TextKey::TeletextProfileRepairHelp,
    TextKey::TeletextAuthoringTitle,
    TextKey::TeletextEffectiveAuthoringTitle,
    TextKey::TeletextEffectiveAuthoringHelp,
    TextKey::TeletextEffectiveAuthoringUnavailable,
    TextKey::TeletextEffectiveAuthoringAbsent,
    TextKey::TeletextEffectiveScopeExpiry,
    TextKey::TeletextPreviewAbsent,
    TextKey::TeletextEffectiveEditorUnavailable,
    TextKey::TeletextAuthoringHelp,
    TextKey::TeletextAuthoringStaticHelp,
    TextKey::TeletextGuideChannels,
    TextKey::TeletextGuideChannelsHelp,
    TextKey::TeletextGuideChannelsUnavailable,
    TextKey::TeletextAuthoringUnavailable,
    TextKey::TeletextDesignName,
    TextKey::TeletextEntryProducer,
    TextKey::TeletextEntryPage,
    TextKey::TeletextEntrySubpage,
    TextKey::TeletextV1Region,
    TextKey::TeletextV1WesternLatin,
    TextKey::TeletextResourceLifecycle,
    TextKey::TeletextResourceLifecycleHelp,
    TextKey::TeletextValidateSaveDraft,
    TextKey::TeletextDraftSaved,
    TextKey::TeletextEditorTitle,
    TextKey::TeletextEditorHelp,
    TextKey::TeletextEditorOwnershipHelp,
    TextKey::TeletextEditorTemplateHelp,
    TextKey::TeletextEditorImportHelp,
    TextKey::TeletextEditorNoPublicationHelp,
    TextKey::TeletextEditorUnavailable,
    TextKey::TeletextEditorExportPage,
    TextKey::TeletextEditorExportSet,
    TextKey::TeletextEditorSidecar,
    TextKey::TeletextEditorFiles,
    TextKey::TeletextEditorImport,
    TextKey::TeletextObjectCopyTitle,
    TextKey::TeletextObjectCopyHelp,
    TextKey::TeletextObjectCopySource,
    TextKey::TeletextObjectCopyNumber,
    TextKey::TeletextObjectCopyAction,
    TextKey::TeletextObjectCopyCurrentHelp,
    TextKey::TeletextObjectCopyInvalid,
    TextKey::TeletextSecondaryDefaultTitle,
    TextKey::TeletextSecondaryDefaultHelp,
    TextKey::TeletextSecondaryDefaultChoice,
    TextKey::TeletextSecondaryDefaultOriginal,
    TextKey::TeletextSecondaryDefaultNone,
    TextKey::TeletextSecondaryDefaultDesignated,
    TextKey::TeletextSecondaryDefaultCode,
    TextKey::TeletextSecondaryDefaultSave,
    TextKey::TeletextSecondaryDefaultCurrentHelp,
    TextKey::TeletextSecondaryDefaultInvalid,
    TextKey::TeletextObjectRemoveTitle,
    TextKey::TeletextObjectRemoveHelp,
    TextKey::TeletextObjectRemoveTarget,
    TextKey::TeletextObjectRemoveAction,
    TextKey::TeletextObjectRemoveCurrentHelp,
    TextKey::TeletextObjectRemoveInvalid,
    TextKey::TeletextObjectAddTitle,
    TextKey::TeletextObjectAddHelp,
    TextKey::TeletextObjectAddResource,
    TextKey::TeletextObjectAddType,
    TextKey::TeletextObjectAddAction,
    TextKey::TeletextObjectAddInvalid,
    TextKey::TeletextObjectAddCurrentHelp,
    TextKey::TeletextResourceBankTitle,
    TextKey::TeletextResourceBankHelp,
    TextKey::TeletextResourceDisplay,
    TextKey::TeletextResourceBankKind,
    TextKey::TeletextResourceBankPage,
    TextKey::TeletextResourceBankSubpage,
    TextKey::TeletextResourceBankCounter,
    TextKey::TeletextResourceBankUpdate,
    TextKey::TeletextResourceBankUnchanged,
    TextKey::TeletextResourceBankChanged,
    TextKey::TeletextResourceBankLastSubpage,
    TextKey::TeletextResourceBankMoreSubpages,
    TextKey::TeletextResourceBankFinalSubpage,
    TextKey::TeletextResourceBankAction,
    TextKey::TeletextResourceBankInvalid,
    TextKey::TeletextSubpageAnnouncementTitle,
    TextKey::TeletextSubpageAnnouncementHelp,
    TextKey::TeletextSubpageAnnouncementDisplays,
    TextKey::TeletextSubpageAnnouncementAction,
    TextKey::TeletextSubpageAnnouncementInvalid,
    TextKey::TeletextObjectAttachmentTitle,
    TextKey::TeletextObjectAttachmentHelp,
    TextKey::TeletextObjectAttachmentAction,
    TextKey::TeletextObjectAttachmentRestoreTitle,
    TextKey::TeletextObjectAttachmentRestoreHelp,
    TextKey::TeletextObjectAttachmentRestoreAction,
    TextKey::TeletextObjectSelectionTitle,
    TextKey::TeletextObjectSelectionHelp,
    TextKey::TeletextObjectSelectionPageTarget,
    TextKey::TeletextObjectSelectionMask,
    TextKey::TeletextObjectSelectionMaskHelp,
    TextKey::TeletextObjectSelectionCalls,
    TextKey::TeletextObjectSelectionMainCalls,
    TextKey::TeletextObjectSelectionCaller,
    TextKey::TeletextObjectSelectionCommand,
    TextKey::TeletextObjectSelectionCurrentTarget,
    TextKey::TeletextObjectSelectionOffset,
    TextKey::TeletextObjectSelectionNoOffset,
    TextKey::TeletextObjectSelectionCallTarget,
    TextKey::TeletextObjectSelectionAction,
    TextKey::TeletextObjectSelectionInvalid,
    TextKey::TeletextResourceEditCurrentHelp,
    TextKey::TeletextObjectTypeActive,
    TextKey::TeletextObjectTypeAdaptive,
    TextKey::TeletextObjectTypePassive,
    TextKey::TeletextEditorLimit,
    TextKey::TeletextEditorMismatch,
    TextKey::TeletextEditorProtected,
    TextKey::TeletextEditorNoChanges,
    TextKey::TeletextEditorSyntax,
    TextKey::TeletextEditorMissingReceipt,
    TextKey::TeletextDeliveryTitle,
    TextKey::TeletextDeliveryHelp,
    TextKey::TeletextDeliveryUnavailable,
    TextKey::TeletextDeliveryEmpty,
    TextKey::TeletextDeliveryIncomplete,
    TextKey::TeletextDeliveryLabel,
    TextKey::TeletextDeliveryRequested,
    TextKey::TeletextDeliveryConfirmed,
    TextKey::TeletextDeliveryWaiting,
    TextKey::TeletextDeliveryApplied,
    TextKey::TeletextDeliveryRejected,
    TextKey::TeletextDeliveryUnconfirmed,
    TextKey::TeletextDeliveryAbsent,
    TextKey::TeletextDeliveryGeneration,
    TextKey::TeletextFieldRevision,
    TextKey::TeletextFieldReady,
    TextKey::TeletextFieldFailed,
    TextKey::TeletextFieldLastFailure,
    TextKey::TeletextFieldHealthTitle,
    TextKey::TeletextFieldHealthBrief,
    TextKey::TeletextFieldHealthHelp,
    TextKey::TeletextGuideRuntimeSnapshot,
    TextKey::TeletextGuideInitialSeed,
    TextKey::TeletextGuideFresh,
    TextKey::TeletextGuideStaticOnly,
    TextKey::TeletextGuideFull,
    TextKey::TeletextGuideNoPages,
    TextKey::TeletextGuideUnavailable,
    TextKey::TeletextGuideLastSuccess,
    TextKey::TeletextGuideLastFailure,
    TextKey::TeletextGuideNext,
    TextKey::TeletextGuideRetry,
    TextKey::TeletextGuideSource,
    TextKey::TeletextGuidePreparation,
    TextKey::TeletextGuideReview,
    TextKey::TeletextGuideReadLimit,
    TextKey::TeletextGuideRecheck,
    TextKey::TeletextGuideQueued,
    TextKey::TeletextGuideRevoked,
    TextKey::TeletextGuideOverdue,
    TextKey::TeletextGuideStale,
    TextKey::TeletextGuideCapturedAt,
    TextKey::TeletextGuideCurrentPreview,
    TextKey::TeletextGuideCurrentPreviewHelp,
    TextKey::TeletextGuideMaintenanceTitle,
    TextKey::TeletextGuideMaintenanceDisabled,
    TextKey::TeletextGuideMaintenanceEmpty,
    TextKey::TeletextGuideMaintenanceSummary,
    TextKey::TeletextGuideMaintenanceUnavailable,
    TextKey::TeletextGuideAttentionChannels,
    TextKey::TeletextGuidePreviewUnavailable,
    TextKey::TeletextGuideMissingAuthorization,
    TextKey::TeletextPublicationTitle,
    TextKey::TeletextPublicationHelp,
    TextKey::TeletextPublicationUnrequested,
    TextKey::TeletextPublicationPending,
    TextKey::TeletextPublicationSelected,
    TextKey::TeletextPublicationUnavailable,
    TextKey::TeletextPublicationRequest,
    TextKey::TeletextPublicationPublish,
    TextKey::TeletextPublicationConflict,
    TextKey::TeletextPublicationRequestSaved,
    TextKey::TeletextPublicationSelectedSaved,
    TextKey::TeletextPublicationReplacePending,
    TextKey::TeletextPreviewTitle,
    TextKey::TeletextPreviewHelp,
    TextKey::AtlasIndex,
    TextKey::AtlasSave,
    TextKey::AtlasSettings,
    TextKey::AtlasColours,
    TextKey::AtlasWhite,
    TextKey::AtlasMagenta,
    TextKey::AtlasBlue,
    TextKey::AtlasNoLink,
    TextKey::AtlasReveal,
    TextKey::AtlasHide,
    TextKey::AtlasCycle,
    TextKey::AtlasPause,
    TextKey::AtlasAddPages,
    TextKey::AtlasTemplate,
    TextKey::AtlasSection,
    TextKey::AtlasDraft,
    TextKey::AtlasPeriod,
    TextKey::AtlasPlay,
    TextKey::AtlasPublished,
    TextKey::AtlasAdvanced,
    TextKey::AtlasGuideIndex,
    TextKey::AtlasGuidePage,
    TextKey::AtlasTheme,
    TextKey::AtlasSubpages,
    TextKey::AtlasNone,
    TextKey::AtlasNoPreview,
    TextKey::AtlasUnsaved,
    TextKey::AtlasText,
    TextKey::AtlasChannelSource,
    TextKey::AtlasFrom,
    TextKey::AtlasClear,
    TextKey::AtlasAuto,
    TextKey::TeletextPreviewPage,
    TextKey::TeletextPreviewSubpage,
    TextKey::TeletextPreviewLoad,
    TextKey::TeletextPreviewDiagnostics,
    TextKey::TeletextPreviewNoDiagnostics,
    TextKey::TeletextPreviewReceiverHeader,
    TextKey::TeletextPreviewVideo,
    TextKey::TeletextPreviewUnresolved,
    TextKey::TeletextDraftMissing,
    TextKey::TeletextLayoutLimit,
    TextKey::TeletextPageEncodingFailed,
    TextKey::TeletextWorkBusy,
    TextKey::TeletextWorkExpired,
    TextKey::TeletextAuthoringRejected,
    TextKey::TeletextPreviewPosition,
    TextKey::TeletextPreviewSource,
    TextKey::TeletextPreviewReload,
    TextKey::TeletextPreviewEditorialTitle,
    TextKey::TeletextPreviewEditorialHelp,
    TextKey::TeletextPreviewRegion,
    TextKey::TeletextPreviewArea,
    TextKey::TeletextPreviewExtent,
    TextKey::TeletextPreviewPermission,
    TextKey::TeletextPreviewFree,
    TextKey::TeletextPreviewZone,
    TextKey::TeletextPreviewGenerated,
    TextKey::TeletextPreviewDynamicField,
    TextKey::TeletextPreviewBinding,
    TextKey::TeletextPreviewNoEditorialMetadata,
    TextKey::TeletextPreviewPanelLeft,
    TextKey::TeletextPreviewPanelMain,
    TextKey::TeletextPreviewPanelRight,
    TextKey::TeletextNavIndex,
    TextKey::TeletextNavRed,
    TextKey::TeletextNavGreen,
    TextKey::TeletextNavYellow,
    TextKey::TeletextNavCyan,
    TextKey::TeletextAuthoringHealthTitle,
    TextKey::TeletextAuthoringHealthAbsentBrief,
    TextKey::TeletextAuthoringHealthAbsentDetail,
    TextKey::TeletextAuthoringHealthValidBrief,
    TextKey::TeletextAuthoringHealthValidDetail,
    TextKey::TeletextAuthoringHealthInvalidBrief,
    TextKey::TeletextAuthoringHealthInvalidDetail,
    TextKey::TeletextAuthoringHealthUnreadableBrief,
    TextKey::TeletextAuthoringHealthUnreadableDetail,
    TextKey::TeletextWorkTitle,
    TextKey::TeletextWorkDefault,
    TextKey::TeletextWorkConfigured,
    TextKey::TeletextWorkInvalid,
    TextKey::TeletextSourceStorageInvalid,
    TextKey::TeletextOutputTitle,
    TextKey::TeletextOutputAbsentBrief,
    TextKey::TeletextOutputAbsentHelp,
    TextKey::TeletextOutputConfiguredBrief,
    TextKey::TeletextOutputConfiguredHelp,
    TextKey::TeletextOutputInvalidBrief,
    TextKey::TeletextOutputInvalidHelp,
    TextKey::TeletextOutputUnreadableBrief,
    TextKey::TeletextOutputUnreadableHelp,
    TextKey::TeletextReadinessTitle,
    TextKey::TeletextReadinessHelp,
    TextKey::TeletextReadinessDone,
    TextKey::TeletextReadinessMissing,
    TextKey::TeletextReadinessAddon,
    TextKey::TeletextReadinessAddonHelp,
    TextKey::TeletextReadinessCapacity,
    TextKey::TeletextCapacityProfileTvguide16,
    TextKey::TeletextCapacityProfileTvguide16Large,
    TextKey::TeletextCapacityActive,
    TextKey::TeletextCapacityCustom,
    TextKey::TeletextCapacityAbsent,
    TextKey::TeletextCapacityInvalid,
    TextKey::TeletextCapacityApplyHelp,
    TextKey::TeletextCapacityConfirmScope,
    TextKey::TeletextCapacityImport,
    TextKey::TeletextCapacityImportReplace,
    TextKey::TeletextInvalidAuthoringFile,
    TextKey::TeletextInvalidOutputFile,
    TextKey::TeletextCapacityReplace,
    TextKey::TeletextCapacityApply,
    TextKey::TeletextCapacitySaved,
    TextKey::TeletextCapacityExists,
    TextKey::TeletextCapacityScopeUnconfirmed,
    TextKey::TeletextReadinessRoute,
    TextKey::TeletextRouteLegacy,
    TextKey::TeletextRouteHybridBuiltin,
    TextKey::TeletextRouteHybridScript,
    TextKey::TeletextRouteHls,
    TextKey::TeletextRouteFixChannel,
    TextKey::TeletextRouteFixGlobal,
    TextKey::TeletextRouteScript,
    TextKey::TeletextReadinessPublished,
    TextKey::TeletextReadinessPending,
    TextKey::TeletextReadinessUnpublished,
    TextKey::TeletextReadinessBroadcast,
    TextKey::TeletextReadinessNoOutputs,
    TextKey::TeletextReadinessDelivering,
    TextKey::TeletextReadinessFailed,
    TextKey::TeletextFailureCapacity,
    TextKey::TeletextFailureDeadline,
    TextKey::TeletextFailureSource,
    TextKey::TeletextFailureTransport,
    TextKey::TeletextDecoderReady,
    TextKey::TeletextDecoderMissing,
    TextKey::TeletextDecoderOptions,
    TextKey::TeletextDecoderHelpFailed,
    TextKey::TeletextDecoderTextFailed,
    TextKey::TeletextDecoderBitmapFailed,
    TextKey::TeletextDecoderOriginalPtsUnavailable,
    TextKey::SourceTeletextDelivery,
    TextKey::SourceTeletextDeliveryHelp,
    TextKey::SourceTeletextDeliveryBurn,
    TextKey::SourceTeletextDeliveryDvb,
    TextKey::InvalidSourceTeletextDelivery,
    TextKey::SourceTeletextDeliveryUnsupported,
    TextKey::TeletextCarriageReady,
    TextKey::TeletextCarriageMissing,
    TextKey::TeletextCarriageInvalid,
    TextKey::TeletextCarriageOutput,
    TextKey::NextRuntimeAvailability,
    TextKey::NextEncoderUnknown,
    TextKey::NextEncoderUnavailable,
    TextKey::NextEncoderSoftware,
    TextKey::NextEncoderFailed,
    TextKey::NextEncoderNvenc,
    TextKey::NextOverlayInvalid,
    TextKey::NextOverlaySchema,
    TextKey::NextOverlayIncomplete,
    TextKey::NextSessionContract,
    TextKey::NextSessionContractBrief,
    TextKey::JavascriptAudioSelectionTitle,
    TextKey::JavascriptAudioSelectionHealthy,
    TextKey::JavascriptAudioSelectionFailures,
    TextKey::JellyfinStreamIndexesTitle,
    TextKey::JellyfinStreamIndexesRepairBrief,
    TextKey::JellyfinStreamIndexesRepair,
    TextKey::LocalDateAddedRepair,
    TextKey::LocalDateAddedRepairBrief,
    TextKey::AddonListDiskUsageTitle,
    TextKey::AddonListDiskUsageBrief,
    TextKey::AddonListDiskUsageUnavailable,
    TextKey::AddonListDiskUsageUnavailableBrief,
    TextKey::AddonListDiskUsageLine,
    TextKey::AddonListsCombinedDiskUsageLine,
    TextKey::AddonMediaListUrl,
    TextKey::AddonMediaListFolder,
    TextKey::AddonMediaListFolderHelp,
    TextKey::DestructiveActions,
    TextKey::ReconcileEntireSource,
    TextKey::ReconcileEntireSourceHelp,
    TextKey::ReconcileQueued,
    TextKey::ReconcileFailed,
    TextKey::ResetAndReload,
    TextKey::ResetAddonMediaListHelp,
    TextKey::SourceHost,
    TextKey::ResetRemoves,
    TextKey::ResetRemovesItems,
    TextKey::ResetRemovesArtifacts,
    TextKey::ResetRemovesRuntime,
    TextKey::ResetRetains,
    TextKey::ResetRetainsSettings,
    TextKey::ResetReloadFailureWarning,
    TextKey::TypeListNameToConfirm,
    TextKey::ResetQueued,
    TextKey::ResetAddonMediaListFailed,
    TextKey::ChapterInput,
    TextKey::ChapterInputHelp,
    TextKey::RestoreProviderChapters,
    TextKey::ManagedByAddon,
    TextKey::Trash,
    TextKey::TrashAlreadyEmpty,
    TextKey::TrashEmpty,
    TextKey::TrashEmptyConfirm,
    TextKey::TrashEmptyConfirmHelp,
    TextKey::TrashSubtitle,
    TextKey::Troubleshooting,
    TextKey::TunerCount,
    TextKey::HdhrDisabledByJwt,
    TextKey::TvShows,
    TextKey::Ui,
    TextKey::Unavailable,
    TextKey::UseActualTimes,
    TextKey::UseCustomPlaybackOrder,
    TextKey::UseChaptersAsMediaItems,
    TextKey::UseChaptersAsMediaItemsHelp,
    TextKey::UseGraphicsElementsDuringFiller,
    TextKey::UseWatermarkDuringFiller,
    TextKey::UseEmbeddedSubtitles,
    TextKey::Uuid,
    TextKey::UntitledItem,
    TextKey::WindowsStartup,
    TextKey::WindowsStartupNeedsRepair,
    TextKey::WindowsStartupUnavailable,
    TextKey::ActiveTranscodeLimit,
    TextKey::ActiveTranscodeLimitHelp,
    TextKey::ActiveTranscodeSuggestionHardware,
    TextKey::ActiveTranscodeSuggestionSoftware,
    TextKey::Peak,
    TextKey::StreamsInUse,
    TextKey::SuggestedTranscodeLimit,
    TextKey::Watermarks,
    TextKey::Width,
    TextKey::WorkAheadSegmenterLimit,
    TextKey::WorkAheadSegmenterLimitHelp,
    TextKey::AccelerationKind,
    TextKey::AddFfmpegProfile,
    TextKey::AddProfile,
    TextKey::AllowBFrames,
    TextKey::AudioBitrate,
    TextKey::AudioBufferSize,
    TextKey::AudioChannels,
    TextKey::AudioFormat,
    TextKey::Audio,
    TextKey::AllowWatermarks,
    TextKey::BitDepth,
    TextKey::Copy,
    TextKey::CopyBlock,
    TextKey::CopyFailed,
    TextKey::CopyNameSuffix,
    TextKey::CopyProfile,
    TextKey::CopyTemplate,
    TextKey::Crop,
    TextKey::DeinterlaceVideo,
    TextKey::Edit,
    TextKey::EditBlock,
    TextKey::EditCollection,
    TextKey::EditDeco,
    TextKey::EditDecoTemplate,
    TextKey::EditFillerPreset,
    TextKey::EditFfmpegProfile,
    TextKey::EditMultiCollection,
    TextKey::EditPlaylist,
    TextKey::EditRerunCollection,
    TextKey::EditTemplate,
    TextKey::FillerKind,
    TextKey::General,
    TextKey::HardwareAcceleration,
    TextKey::HardwareIfPossible,
    TextKey::NewProfileName,
    TextKey::ProfileDeleteDefault,
    TextKey::ProfileDeleteInUse,
    TextKey::ProfileDeleteFailed,
    TextKey::NoneOption,
    TextKey::NumHelp,
    TextKey::OptionalDisplayTitle,
    TextKey::TranscodeAudio,
    TextKey::NormalizeColors,
    TextKey::NormalizeFramerate,
    TextKey::NormalizeLoudness,
    TextKey::TranscodeVideo,
    TextKey::Off,
    TextKey::Pad,
    TextKey::PadNearestFifteenMinutes,
    TextKey::PadNearestFiveMinutes,
    TextKey::PadNearestTenMinutes,
    TextKey::PadNearestThirtyMinutes,
    TextKey::PadMode,
    TextKey::PadToNearestMinute,
    TextKey::PointHelp,
    TextKey::ProfileCopied,
    TextKey::ProfileNotFound,
    TextKey::QsvExtraHardwareFrames,
    TextKey::Resolution,
    TextKey::SampleRateKhz,
    TextKey::SaveDecoTemplate,
    TextKey::SaveProfile,
    TextKey::SaveFillerPreset,
    TextKey::SaveRerunCollection,
    TextKey::SaveSequentialSchedule,
    TextKey::SaveTemplate,
    TextKey::SaveBlock,
    TextKey::ScaleAndPad,
    TextKey::ScalingBehavior,
    TextKey::OutputDynamicRange,
    TextKey::OutputDynamicRangeCopyHint,
    TextKey::HdrStaticMetadataHint,
    TextKey::HdrMasteringDisplay,
    TextKey::HdrMaxCll,
    TextKey::HdrMaxFall,
    TextKey::Software,
    TextKey::Stretch,
    TextKey::TargetLoudnessLufs,
    TextKey::ThreadCountAuto,
    TextKey::NativeEngineOnlyHelp,
    TextKey::TonemapAlgorithm,
    TextKey::VaapiDevicePath,
    TextKey::VaapiDisplay,
    TextKey::VaapiDriver,
    TextKey::Video,
    TextKey::VideoBitrate,
    TextKey::VideoBufferSize,
    TextKey::VideoFormat,
    TextKey::VideoPreset,
    TextKey::VideoTune,
    TextKey::VideoProfile,
    TextKey::ViewCollection,
    TextKey::ViewPlaylist,
    TextKey::AddAll,
    TextKey::AddAllToCollection,
    TextKey::AddAllToPlaylist,
    TextKey::AddedItemToPlaylist,
    TextKey::AddedArtistToSchedule,
    TextKey::AddedMovieToSchedule,
    TextKey::AddedSeasonToSchedule,
    TextKey::AddedShowToSchedule,
    TextKey::AddingItem,
    TextKey::AddingItemToPlaylist,
    TextKey::Artists,
    TextKey::ClearSelection,
    TextKey::Collection,
    TextKey::CollectionNameRequired,
    TextKey::CollectionNotFound,
    TextKey::CollectionRenamed,
    TextKey::EditAddonMediaListProperties,
    TextKey::EnterAddonMediaListUrl,
    TextKey::EnterSearchQuery,
    TextKey::Episodes,
    TextKey::LoadingCollections,
    TextKey::LoadingPlaylistGroups,
    TextKey::LoadingPlaylists,
    TextKey::GeneratePlaylist,
    TextKey::GeneratePlaylistFromSortedAddonMediaListItems,
    TextKey::MusicVideos,
    TextKey::NewCollectionName,
    TextKey::NoMediaMatched,
    TextKey::SearchPrimaryOnly,
    TextKey::SearchIncludeVersions,
    TextKey::NoItemsToAdd,
    TextKey::NoItemsToPreview,
    TextKey::NoPlaylistsInGroup,
    TextKey::PleaseChoosePlaylist,
    TextKey::RequestFailed,
    TextKey::Released,
    TextKey::SaveAs,
    TextKey::Seasons,
    TextKey::SeeAll,
    TextKey::SelectAll,
    TextKey::SelectGroup,
    TextKey::SelectPlaylist,
    TextKey::SelectSearchCollectionHelp,
    TextKey::SelectSearchPlaylistHelp,
    TextKey::Selected,
    TextKey::SelectCollectionToAddThisMovie,
    TextKey::SelectPlaylistToAddThisMovie,
    TextKey::Add,
    TextKey::AddLibrary,
    TextKey::Address,
    TextKey::AddressRequired,
    TextKey::ApiKey,
    TextKey::ApiKeyRequired,
    TextKey::MediaServerDiscoveryFailed,
    TextKey::AuthorizedRedirecting,
    TextKey::CheckingEveryTwoSeconds,
    TextKey::ClickAuthorizePlex,
    TextKey::ClickPlayoutItemHelp,
    TextKey::ConfigureConnection,
    TextKey::SearchAddons,
    TextKey::SearchItems,
    TextKey::AllStatuses,
    TextKey::AddonListsWarningsOnly,
    TextKey::NoAddonListsWithWarnings,
    TextKey::AddonListSourceId,
    TextKey::JellyfinEmptyTitle,
    TextKey::JellyfinSetupHelp,
    TextKey::ScanAllLibraries,
    TextKey::ScanAllSummary,
    TextKey::LibraryRemovalHelp,
    TextKey::JellyfinRemovalHelp,
    TextKey::Connection,
    TextKey::DeepScanCollections,
    TextKey::DeepScanLibrary,
    TextKey::DeepScanConfirmationQuestion,
    TextKey::DeepScanConfirmationWarning,
    TextKey::LibraryScanJavascriptRequired,
    TextKey::DeepScan,
    TextKey::EditLibrary,
    TextKey::EnterOnePathPerLine,
    TextKey::Error,
    TextKey::Expression,
    TextKey::ExternalCollections,
    TextKey::Kind,
    TextKey::Library,
    TextKey::LibraryKind,
    TextKey::LibraryPaths,
    TextKey::FolderPreview,
    TextKey::FolderPreviewHelp,
    TextKey::FolderPreviewCandidates,
    TextKey::FolderPreviewPartial,
    TextKey::FolderPreviewUnavailable,
    TextKey::FolderIgnoredExtension,
    TextKey::FolderUnsupportedNesting,
    TextKey::FolderEmptyShow,
    TextKey::FolderUnreadable,
    TextKey::FolderRepeated,
    TextKey::FolderDepthLimit,
    TextKey::FolderInspected,
    TextKey::FolderExtras,
    TextKey::FolderHidden,
    TextKey::LocalLibraryPathAbsolute,
    TextKey::LocalLibraryPathExists,
    TextKey::LocalLibraryPathConflict,
    TextKey::LocalLibraries,
    TextKey::LocalPath,
    TextKey::MediaKind,
    TextKey::NoLibrariesConfigured,
    TextKey::NoPlayoutItemsInWindow,
    TextKey::NoPlayoutsFound,
    TextKey::NoSchedulingContext,
    TextKey::NoPathReplacements,
    TextKey::Paths,
    TextKey::PathReplacements,
    TextKey::PlexSignInHelp,
    TextKey::Remote,
    TextKey::RemotePath,
    TextKey::Remove,
    TextKey::RemoveBlockFromTemplate,
    TextKey::RemoveBreakContent,
    TextKey::RemoveContent,
    TextKey::RemoveDecoFromTemplate,
    TextKey::Retry,
    TextKey::Saved,
    TextKey::Saving,
    TextKey::QuickScan,
    TextKey::ScanCollections,
    TextKey::ScanFailed,
    TextKey::ScanLibrary,
    TextKey::ScanQueued,
    TextKey::Scanning,
    TextKey::Server,
    TextKey::ServerAddress,
    TextKey::PlexRefreshFailed,
    TextKey::ReauthenticatePlex,
    TextKey::PlexMissingServer,
    TextKey::PlexMissingHelp,
    TextKey::PlexSignedOutHelp,
    TextKey::PlexRemoveServerHelp,
    TextKey::PlexSignInFailed,
    TextKey::SignIn,
    TextKey::SignOut,
    TextKey::SignedOut,
    TextKey::SignInToPlex,
    TextKey::SignOutOfPlex,
    TextKey::Sync,
    TextKey::WaitingForPlexAuthorization,
    TextKey::AddChannel,
    TextKey::ChannelPackageImport,
    TextKey::ChannelPackageFile,
    TextKey::ChannelPackageHelp,
    TextKey::ChannelPackageReview,
    TextKey::ChannelPackageBundled,
    TextKey::ChannelPackageHost,
    TextKey::ChannelPackageScope,
    TextKey::ChannelPackageCreate,
    TextKey::ChannelPackageCreated,
    TextKey::ChannelPackageManage,
    TextKey::ChannelPackageNone,
    TextKey::ChannelPackageManageHelp,
    TextKey::ChannelPackageManageFailed,
    TextKey::ChannelPackageRefresh,
    TextKey::ChannelPackageRefreshQueued,
    TextKey::ChannelPackageDailyStart,
    TextKey::ChannelPackageDailyStop,
    TextKey::ChannelPackageDailyEnabled,
    TextKey::ChannelPackageDailyDisabled,
    TextKey::ChannelPackageDetach,
    TextKey::ChannelPackageDetachScope,
    TextKey::ChannelPackageDetached,
    TextKey::ChannelPackageReplace,
    TextKey::ChannelPackageReplaceScope,
    TextKey::ChannelPackageReplaced,
    TextKey::ChannelPackageImported,
    TextKey::ChannelPackageReady,
    TextKey::ChannelPackageRetained,
    TextKey::ChannelPackageActiveBundle,
    TextKey::ChannelPackageLastAttempt,
    TextKey::ChannelPackageRecovery,
    TextKey::ChannelPackageRetried,
    TextKey::ChannelPackageNoProvider,
    TextKey::ChannelPackageAmbiguous,
    TextKey::ChannelPackageUnsupported,
    TextKey::ChannelPackageProviderFailed,
    TextKey::ChannelPackageNotSingle,
    TextKey::ChannelPackageUnavailable,
    TextKey::ChannelPackageUnknown,
    TextKey::ChannelPackageInterrupted,
    TextKey::ChannelProgramming,
    TextKey::ChannelProgrammingPending,
    TextKey::ChannelProgrammingFeed,
    TextKey::ChannelProgrammingUnresolved,
    TextKey::ChannelProgrammingPublication,
    TextKey::ChannelPackageCancelled,
    TextKey::ChannelPackageInvalid,
    TextKey::ChannelPackageTooLarge,
    TextKey::ChannelPackageStale,
    TextKey::ChannelPackageConflict,
    TextKey::ChannelPackageFailed,
    TextKey::ChannelPackageHealth,
    TextKey::ChannelPackageArtworkMissing,
    TextKey::ChannelPackageArtworkMissingBrief,
    TextKey::Any,
    TextKey::BlockPlayoutTroubleshooting,
    TextKey::BlockPlayoutHistory,
    TextKey::Categories,
    TextKey::CategoriesHelp,
    TextKey::Channel,
    TextKey::ChannelCouldNotBeSaved,
    TextKey::ChannelDisabled,
    TextKey::ChannelHiddenFromEpg,
    TextKey::ChannelLogo,
    TextKey::ChannelLogoPreview,
    TextKey::ChannelLogoUploadFailed,
    TextKey::Check,
    TextKey::Continuous,
    TextKey::DateAndTime,
    TextKey::DefaultOption,
    TextKey::DefaultSchedule,
    TextKey::DeleteChannel,
    TextKey::DownloadMediaSample,
    TextKey::DownloadResults,
    TextKey::DisableWatermarks,
    TextKey::EditChannel,
    TextKey::EditChannelNumbers,
    TextKey::EditNumbers,
    TextKey::ExternalLogoUrl,
    TextKey::Fail,
    TextKey::Fallback,
    TextKey::FallbackFiller,
    TextKey::FfmpegProfile,
    TextKey::FirstPage,
    TextKey::FirstRunPlaybackOrder,
    TextKey::Forced,
    TextKey::GenerateSubtitles,
    TextKey::Generated,
    TextKey::Details,
    TextKey::Full,
    TextKey::Group,
    TextKey::FfmpegRuntime,
    TextKey::FfmpegRuntimeDownloaded,
    TextKey::FfmpegRuntimeLatestRelease,
    TextKey::FfmpegRuntimeRelease,
    TextKey::FfmpegRuntimeSource,
    TextKey::FfmpegRuntimeSourceDownloaded,
    TextKey::FfmpegRuntimeSourceManaged,
    TextKey::FfmpegRuntimeSourceOverride,
    TextKey::FfmpegRuntimeSourcePath,
    TextKey::FfmpegRuntimeSourceUnknown,
    TextKey::FfmpegRuntimeUpdateAvailable,
    TextKey::FfmpegRuntimeUpdateCheckFailed,
    TextKey::FfmpegRuntimeUpdateFailed,
    TextKey::FfmpegRuntimeUpToDate,
    TextKey::FfmpegRuntimeUpdated,
    TextKey::FfmpegRuntimeVersion,
    TextKey::HealthNoPersistedRun,
    TextKey::MainNavigation,
    TextKey::SkipToMainContent,
    TextKey::HealthAutoRefresh,
    TextKey::HealthCheckResults,
    TextKey::HealthPersistedRunHelp,
    TextKey::HistoryDetails,
    TextKey::HlsDirect,
    TextKey::HlsSegmenter,
    TextKey::Hours,
    TextKey::IdleBehavior,
    TextKey::IdleBehaviorHelp,
    TextKey::Info,
    TextKey::Import,
    TextKey::IsEnabled,
    TextKey::Json,
    TextKey::KeepRunning,
    TextKey::Key,
    TextKey::LastMidFillerHelp,
    TextKey::LastPage,
    TextKey::Level,
    TextKey::LoadingMediaInfo,
    TextKey::Logs,
    TextKey::PlaybackSpeed,
    TextKey::Logo,
    TextKey::MediaItem,
    TextKey::Message,
    TextKey::MissingMediaItemQueryParameter,
    TextKey::Mirror,
    TextKey::MirrorOptionsHelp,
    TextKey::MirrorSourceChannel,
    TextKey::MusicVideoCreditsMode,
    TextKey::MusicVideoCreditsTemplate,
    TextKey::NoMatchingRecordsFound,
    TextKey::NoFfmpegProfiles,
    TextKey::NoBlockPlayoutSelected,
    TextKey::NoBlocks,
    TextKey::NoHistory,
    TextKey::NoMessages,
    TextKey::NvidiaCapabilitiesNotCollected,
    TextKey::Number,
    TextKey::OnDemand,
    TextKey::MatchedPointsHelp,
    TextKey::Packets,
    TextKey::Pass,
    TextKey::ParityDebt,
    TextKey::PlaybackTroubleshooting,
    TextKey::Play,
    TextKey::PlayoutTimeline,
    TextKey::PlayoutMode,
    TextKey::PlayoutModeHelp,
    TextKey::PlayoutOffset,
    TextKey::PlayoutSource,
    TextKey::PlayoutSourceHelp,
    TextKey::Preview,
    TextKey::PreviewBlockPlayout,
    TextKey::PreviewChannel,
    TextKey::ChannelPreview,
    TextKey::ReloadStream,
    TextKey::StopPreview,
    TextKey::OpenFullPlayer,
    TextKey::BackToChannels,
    TextKey::NowPlaying,
    TextKey::UpNext,
    TextKey::ProgrammeGuide,
    TextKey::EpgPreview,
    TextKey::EpgPreviewDescription,
    TextKey::EpgBlockNames,
    TextKey::EpgZoom,
    TextKey::EpgZoomIn,
    TextKey::EpgZoomOut,
    TextKey::EpgHourUnit,
    TextKey::EpgNow,
    TextKey::NoEpgChannels,
    TextKey::ScheduleGap,
    TextKey::Filler,
    TextKey::NoProgramming,
    TextKey::ChannelDisabledPreview,
    TextKey::ChannelNotAiring,
    TextKey::ChannelNoPlayout,
    TextKey::PreviewIdle,
    TextKey::PreviewConnecting,
    TextKey::PreviewLive,
    TextKey::PreviewErrorSlate,
    TextKey::PreviewOutputUnknown,
    TextKey::PreviewPaused,
    TextKey::PreviewRecovering,
    TextKey::PreviewStopped,
    TextKey::PreviewUnsupported,
    TextKey::PreviewAuthorizationFailed,
    TextKey::PreviewQueued,
    TextKey::PreviewRunning,
    TextKey::PreviewCompleted,
    TextKey::PreviewCancelling,
    TextKey::PreviewProgrammeSeek,
    TextKey::PreviewProgrammeSeekHelp,
    TextKey::PreviewTimestamp,
    TextKey::PreviewStartHelp,
    TextKey::PreviewStartRequired,
    TextKey::PreviewStartInvalid,
    TextKey::PreviewAlreadyRunning,
    TextKey::PreviewCleanupUnconfirmed,
    TextKey::PreviewConfigurationInvalid,
    TextKey::PreviewStartupFailed,
    TextKey::PreviewUnavailable,
    TextKey::PreviewCapacityReached,
    TextKey::PreviewNetworkError,
    TextKey::PreviewMediaError,
    TextKey::PreviewDerivativeNote,
    TextKey::JavascriptRequiredPlayback,
    TextKey::ConfirmStopTranscodeSession,
    TextKey::PreviewPlaylistPlayout,
    TextKey::PreferredAudioTitle,
    TextKey::PreferredSubtitleLanguage,
    TextKey::QsvCapabilitiesNotCollected,
    TextKey::RemoveStoredLogo,
    TextKey::SaveChannel,
    TextKey::SaveChannels,
    TextKey::Second,
    TextKey::Seconds,
    TextKey::SelectProfile,
    TextKey::SequentialSchedule,
    TextKey::SequentialScheduleValidation,
    TextKey::SeekSeconds,
    TextKey::Schema,
    TextKey::ShowDisabled,
    TextKey::TeletextEnabled,
    TextKey::ShowInEpg,
    TextKey::XmltvBlockNames,
    TextKey::SlugSeconds,
    TextKey::SlugSecondsHelp,
    TextKey::Song,
    TextKey::SongVideoMode,
    TextKey::SortById,
    TextKey::SortByLevel,
    TextKey::SortByName,
    TextKey::SortByTimestamp,
    TextKey::Stable,
    TextKey::StopOnDisconnect,
    TextKey::StabilityMeter,
    TextKey::StopScheduling,
    TextKey::StopSchedulingBlockItems,
    TextKey::StopTranscodeSession,
    TextKey::StartFromBeginning,
    TextKey::StreamSelector,
    TextKey::StreamSelectorMode,
    TextKey::StreamingEngine,
    TextKey::NextEngineTextSubtitleMode,
    TextKey::NextEngineTextSubtitleModeHelp,
    TextKey::InvalidNextEngineTextSubtitleMode,
    TextKey::SubtitleBurn,
    TextKey::SubtitleConvertIfPossible,
    TextKey::PreviewCaptions,
    TextKey::InvalidStreamingEngine,
    TextKey::StreamingMode,
    TextKey::Styles,
    TextKey::Subtitle,
    TextKey::SubtitleMode,
    TextKey::UseChannelSetting,
    TextKey::ScheduleSubtitleModeHelp,
    TextKey::SubtitleModeHelp,
    TextKey::Timestamp,
    TextKey::Timeline,
    TextKey::Target,
    TextKey::Tags,
    TextKey::Tools,
    TextKey::TranscodeMode,
    TextKey::TranscodeModeHelp,
    TextKey::TroubleshootPlayback,
    TextKey::TroubleshootChannel,
    TextKey::TroubleshootingReports,
    TextKey::TroubleshootingPlaybackStartDebt,
    TextKey::UnableToLoadMediaInfo,
    TextKey::UnableToLoadPlaybackTroubleshooting,
    TextKey::UploadLogo,
    TextKey::UploadLogoHelp,
    TextKey::Warning,
    TextKey::Watermark,
    TextKey::WatermarkIds,
    TextKey::WatermarkMode,
    TextKey::Window,
    TextKey::WithProgress,
    TextKey::Writers,
    TextKey::Validate,
    TextKey::Yaml,
    TextKey::YamlFile,
    TextKey::Messages,
    TextKey::CollectionName,
    TextKey::MediaItemType,
    TextKey::MediaItemTitle,
    TextKey::ActualSize,
    TextKey::AddWatermark,
    TextKey::AspectRatioGuides,
    TextKey::BottomLeft,
    TextKey::BottomMiddle,
    TextKey::BottomRight,
    TextKey::CopyWatermark,
    TextKey::CopyOf,
    TextKey::CurrentImage,
    TextKey::Custom,
    TextKey::ChannelLogoPreviewUnavailable,
    TextKey::DeleteWatermark,
    TextKey::DurationSeconds,
    TextKey::DangerButton,
    TextKey::DeleteDialog,
    TextKey::Decrement,
    TextKey::EditWatermark,
    TextKey::EnableWatermarkToPreview,
    TextKey::DisabledButton,
    TextKey::Dialogs,
    TextKey::Frequency,
    TextKey::GeneratingPreview,
    TextKey::HorizontalMarginPercent,
    TextKey::GuideFourThree,
    TextKey::Identity,
    TextKey::Image,
    TextKey::ImageSource,
    TextKey::Intermittent,
    TextKey::IntermittentTiming,
    TextKey::LeftMiddle,
    TextKey::Location,
    TextKey::MiddleCenter,
    TextKey::Mode,
    TextKey::Minutes,
    TextKey::Moods,
    TextKey::ModalCancelled,
    TextKey::ModalConfirmed,
    TextKey::NewName,
    TextKey::NativeAssetDimensions,
    TextKey::NextWatermark,
    TextKey::Opacity,
    TextKey::OpacityExpression,
    TextKey::OpacityOneToHundred,
    TextKey::Permanent,
    TextKey::PerPass,
    TextKey::PlaceWithinSourceContent,
    TextKey::Placement,
    TextKey::PlacementPreview,
    TextKey::PreviewFailed,
    TextKey::PreviewReferenceFullHd,
    TextKey::PreviousWatermark,
    TextKey::RightMiddle,
    TextKey::SaveWatermark,
    TextKey::Scaled,
    TextKey::SelectCustomImageToPreview,
    TextKey::Size,
    TextKey::TopLeft,
    TextKey::TopMiddle,
    TextKey::TopRight,
    TextKey::UploadFailed,
    TextKey::UploadImage,
    TextKey::UnsavedChanges,
    TextKey::UnsavedWatermarkChangesMessage,
    TextKey::VerticalMarginPercent,
    TextKey::WatermarkCopied,
    TextKey::WatermarkNotFound,
    TextKey::WatermarkPlacementPreview,
    TextKey::WatermarkPreview,
    TextKey::WatermarkNavigation,
    TextKey::WidthPercent,
    TextKey::ZIndex,
    TextKey::DiscardChanges,
    TextKey::XmltvBlockBehavior,
    TextKey::XmltvTimeZone,
    TextKey::Xmltv,
    TextKey::Inherit,
    TextKey::Override,
    TextKey::Replace,
    TextKey::TrimToFit,
    TextKey::Yes,
    TextKey::Buttons,
    TextKey::CheckValue,
    TextKey::ChannelName,
    TextKey::ChannelNumber,
    TextKey::EnterName,
    TextKey::ErrorOccurred,
    TextKey::ErrorToast,
    TextKey::ExampleModal,
    TextKey::ExampleModalBody,
    TextKey::FormInputs,
    TextKey::Icons,
    TextKey::IncrementBadge,
    TextKey::InfoToast,
    TextKey::JustFyi,
    TextKey::LinkButton,
    TextKey::NumValue,
    TextKey::OpenModal,
    TextKey::OperationSucceeded,
    TextKey::PagedTableDemo,
    TextKey::PrimaryButton,
    TextKey::SecondaryButton,
    TextKey::SelectValue,
    TextKey::SomethingMightBeWrong,
    TextKey::SuccessToast,
    TextKey::TextButton,
    TextKey::TextValue,
    TextKey::Toasts,
    TextKey::WarningToast,
    TextKey::YamlScript,
    TextKey::AddPlayout,
    TextKey::ClassicScheduleMenu,
    TextKey::BlockScheduleMenu,
    TextKey::SequentialScheduleMenu,
    TextKey::ScriptedScheduleMenu,
    TextKey::JsonDizqueTvScheduleMenu,
    TextKey::ResetAllPlayouts,
    TextKey::PlayoutBuildQueued,
    TextKey::PlayoutBuildsQueued,
    TextKey::SearchForPlayouts,
    TextKey::PlayoutDetail,
    TextKey::ShowFiller,
    TextKey::EditPlayout,
    TextKey::RefreshPlayout,
    TextKey::ResetPlayout,
    TextKey::RebuildPlayout,
    TextKey::PlayoutRebuildMode,
    TextKey::ContinuePlayout,
    TextKey::PlayoutContinueHelp,
    TextKey::PlayoutRefreshHelp,
    TextKey::PlayoutResetHelp,
    TextKey::KeepCurrentProgramme,
    TextKey::KeepCurrentProgrammeHelp,
    TextKey::ReplaceCurrentProgrammeHelp,
    TextKey::QueuePlayoutBuild,
    TextKey::InvalidPlayoutBuildMode,
    TextKey::PlayoutContinueStateIncomplete,
    TextKey::PlayoutClassicTimelineRejected,
    TextKey::ScheduleReset,
    TextKey::SchedulePlayoutReset,
    TextKey::EditExternalJsonFile,
    TextKey::DeletePlayout,
    TextKey::Troubleshoot,
    TextKey::DailyResetTime,
    TextKey::DoNotAutomaticallyReset,
    TextKey::SaveChanges,
    TextKey::ExternalJsonFileLabel,
    TextKey::EditExternalJsonFilePrompt,
    TextKey::UnscheduledPlayoutItem,
    TextKey::DisabledChannelsAlreadyHavePlayout,
    TextKey::ProgramSchedule,
    TextKey::SequentialScheduleFileHelp,
    TextKey::BlockTemplatesAddedLater,
    TextKey::UnsupportedPlayoutKind,
    TextKey::ClassicPlayout,
    TextKey::ClassicPlayoutState,
    TextKey::ScriptedPlayoutState,
    TextKey::ScriptedTeletextOverrideUnavailable,
    TextKey::ScriptedTeletextGenerationUnavailable,
    TextKey::BlockPlayoutState,
    TextKey::YamlPlayoutState,
    TextKey::ExternalJsonPlayoutState,
    TextKey::ExternalJsonDirectHelp,
    TextKey::ExternalJsonAcceptedHelp,
    TextKey::ExternalJsonSourceHelp,
    TextKey::ExternalJsonInvalidHelp,
    TextKey::ExternalJsonSourceChangedHelp,
    TextKey::ExternalJsonNextHelp,
    TextKey::ExternalJsonExpiredHelp,
    TextKey::ExternalJsonBuildFailedHelp,
    TextKey::ExternalJsonDirect,
    TextKey::ExternalJsonControlled,
    TextKey::AcceptedRevision,
    TextKey::PlayoutContinuityUnavailable,
    TextKey::BlockPlayoutEmpty,
    TextKey::ScriptedTimelineRejected,
    TextKey::ScanRefreshState,
    TextKey::SubtitleEncoding,
    TextKey::SubtitleEncodingBrief,
    TextKey::SubtitleEncodingMessage,
    TextKey::SubtitleCleanup,
    TextKey::SubtitleCleanupMessage,
    TextKey::SubtitleCleanupBrief,
    TextKey::SubtitleCacheRepairPendingMessage,
    TextKey::SubtitleCacheRepairPendingBrief,
    TextKey::ArtworkOrphans,
    TextKey::ArtworkOrphansMessage,
    TextKey::ArtworkOrphansBrief,
    TextKey::ArtworkCardinality,
    TextKey::HlsLiveDelivery,
    TextKey::Av1OutputCompatibility,
    TextKey::BlockPlayout,
    TextKey::ScriptedPlayout,
    TextKey::AlternateSchedules,
    TextKey::EditAlternateSchedules,
    TextKey::PlayoutTemplates,
    TextKey::EditTemplates,
    TextKey::DefaultDeco,
    TextKey::EnableDefaultDeco,
    TextKey::SaveDefaultDeco,
    TextKey::SaveScriptedSchedule,
    TextKey::EraseItems,
    TextKey::ErasedPlayoutItems,
    TextKey::SavedDefaultDeco,
    TextKey::SavedScriptedSchedule,
    TextKey::Maintenance,
    TextKey::SaveAlternateSchedules,
    TextKey::AddAlternateSchedule,
    TextKey::SaveTemplates,
    TextKey::PreviewCalendar,
    TextKey::EditContent,
    TextKey::PlayoutNestedCatchAllHelp,
    TextKey::PlayoutNestedPriorityHelp,
    TextKey::DaysOfWeek,
    TextKey::DaysOfMonth,
    TextKey::Months,
    TextKey::LimitToDateRange,
    TextKey::StartDay,
    TextKey::EndDay,
    TextKey::Enable,
    TextKey::Up,
    TextKey::Down,
    TextKey::Weekdays,
    TextKey::Weekends,
    TextKey::Sunday,
    TextKey::Monday,
    TextKey::Tuesday,
    TextKey::Wednesday,
    TextKey::Thursday,
    TextKey::Friday,
    TextKey::Saturday,
    TextKey::January,
    TextKey::February,
    TextKey::March,
    TextKey::April,
    TextKey::May,
    TextKey::June,
    TextKey::July,
    TextKey::August,
    TextKey::September,
    TextKey::October,
    TextKey::November,
    TextKey::December,
    TextKey::JanuaryShort,
    TextKey::FebruaryShort,
    TextKey::MarchShort,
    TextKey::AprilShort,
    TextKey::MayShort,
    TextKey::JuneShort,
    TextKey::JulyShort,
    TextKey::AugustShort,
    TextKey::SeptemberShort,
    TextKey::OctoberShort,
    TextKey::NovemberShort,
    TextKey::DecemberShort,
    TextKey::ElementGroups,
    TextKey::ElementGroupDescription,
    TextKey::ElementGroupAdd,
    TextKey::ElementGroupSearch,
    TextKey::ElementGroupAllTypes,
    TextKey::ElementGroupWithText,
    TextKey::ElementGroupWithGraphics,
    TextKey::ElementGroupWithBoth,
    TextKey::ElementGroupAllChannels,
    TextKey::ElementGroupUnlinked,
    TextKey::ElementGroupLinkedTo,
    TextKey::ElementGroupItem,
    TextKey::ElementGroupItems,
    TextKey::ElementGroupPage,
    TextKey::ElementGroupPages,
    TextKey::ElementGroupGraphic,
    TextKey::ElementGroupGraphics,
    TextKey::ElementGroupChannel,
    TextKey::ElementGroupChannels,
    TextKey::ElementGroupOne,
    TextKey::ElementGroupMany,
    TextKey::ElementGroupLink,
    TextKey::ElementGroupExport,
    TextKey::ElementGroupEmpty,
    TextKey::ElementGroupHelp,
    TextKey::ElementGroupHelpBody,
    TextKey::ElementGroupJs,
    TextKey::ElementGroupEdit,
    TextKey::ElementGroupName,
    TextKey::ElementGroupElements,
    TextKey::ElementGroupFind,
    TextKey::ElementGroupByName,
    TextKey::ElementGroupSave,
    TextKey::ElementGroupLinkChannels,
    TextKey::ElementGroupFindChannel,
    TextKey::ElementGroupByNumber,
    TextKey::ElementGroupAlreadyLinked,
    TextKey::ElementGroupLinkHelp,
    TextKey::ElementGroupReview,
    TextKey::ElementGroupImpact,
    TextKey::ElementGroupUsed,
    TextKey::ElementGroupShared,
    TextKey::ElementGroupResolve,
    TextKey::ElementGroupReuse,
    TextKey::ElementGroupUse,
    TextKey::ElementGroupSkip,
    TextKey::ElementGroupSkipped,
    TextKey::ElementGroupUnlink,
    TextKey::ElementGroupNewLink,
    TextKey::ElementGroupUpdated,
    TextKey::ElementGroupNoChange,
    TextKey::ElementGroupRetained,
    TextKey::ElementGroupRemoved,
    TextKey::ElementGroupUnchanged,
    TextKey::ElementGroupKeepItems,
    TextKey::ElementGroupRename,
    TextKey::ElementGroupStream,
    TextKey::ElementGroupPending,
    TextKey::ElementGroupPendingHelp,
    TextKey::ElementGroupPublish,
    TextKey::ElementGroupExportTitle,
    TextKey::ElementGroupInFile,
    TextKey::ElementGroupFiles,
    TextKey::ElementGroupIncludes,
    TextKey::ElementGroupImages,
    TextKey::ElementGroupFonts,
    TextKey::ElementGroupExcluded,
    TextKey::ElementGroupExportHelp,
    TextKey::ElementGroupDownload,
    TextKey::ElementGroupMissing,
    TextKey::ElementGroupMissingHelp,
    TextKey::ElementGroupBlocked,
    TextKey::ElementGroupLocal,
    TextKey::ElementGroupInvalid,
    TextKey::ElementGroupDuplicate,
    TextKey::ElementGroupDuplicatePage,
    TextKey::ElementGroupStale,
    TextKey::ElementGroupUnavailable,
    TextKey::TeletextElementInGroup,
    TextKey::ElementGroupNoPublication,
    TextKey::ElementGroupOutputOff,
    TextKey::ElementGroupNoFreePage,
    TextKey::ElementGroupExportUnavailable,
    TextKey::TeletextElements,
    TextKey::TeletextElementsHelp,
    TextKey::NoTeletextElements,
    TextKey::NoTeletextElementsHelp,
    TextKey::UploadTeletextPage,
    TextKey::UploadTeletextPageHelp,
    TextKey::TeletextElementChannelErrorElement,
    TextKey::TeletextElementChannelErrorPageInUse,
    TextKey::TeletextElementChannelSaved,
    TextKey::TeletextElementChannelRemoved,
    TextKey::TeletextElementChannelClash,
    TextKey::TeletextElementChannelLinked,
    TextKey::TeletextElementChannelKind,
    TextKey::TeletextElementChannelUnavailable,
    TextKey::TeletextElementChannelOneOn,
    TextKey::TeletextElementChannelCountOn,
    TextKey::TeletextElementChannelEmptyHelp,
    TextKey::TeletextElementChannelNoLibrary,
    TextKey::TeletextElementChannelAllLinked,
    TextKey::TeletextElementChannelElement,
    TextKey::TeletextElementChannelPage,
    TextKey::TeletextElementChannelPageHelp,
    TextKey::TeletextElementChannelAdd,
    TextKey::TeletextElementChannelBroadcastHelp,
    TextKey::TeletextCustomPageIssuePageNumber,
    TextKey::TeletextCustomPageIssueUnsetField,
    TextKey::TeletextCustomPageIssueUnreadable,
    TextKey::TeletextCustomPageIssueDoubleHeight,
    TextKey::TeletextCustomPagesBlocked,
    TextKey::TeletextElementChannelLibrary,
    TextKey::TeletextElementChannelState,
    TextKey::TeletextElementChannelOn,
    TextKey::TeletextElementAdvanced,
    TextKey::TeletextElementCharacterSet,
    TextKey::TeletextElementCountChannels,
    TextKey::TeletextElementOneChannel,
    TextKey::TeletextElementCountFieldsLinked,
    TextKey::TeletextElementOneFieldLinked,
    TextKey::TeletextElementCountFieldsToChoose,
    TextKey::TeletextElementOneFieldToChoose,
    TextKey::TeletextElementCountSubpages,
    TextKey::TeletextElementOneSubpage,
    TextKey::TeletextElementDeleteConfirm,
    TextKey::TeletextElementDeleteConfirmUsed,
    TextKey::TeletextElementDeleteElement,
    TextKey::TeletextElementDeleted,
    TextKey::TeletextElementDetails,
    TextKey::TeletextElementDownloadTti,
    TextKey::TeletextElementEnhancementPackets,
    TextKey::TeletextElementErrorConfirmDelete,
    TextKey::TeletextElementErrorCycle,
    TextKey::TeletextElementErrorDamaged,
    TextKey::TeletextElementErrorDuplicateName,
    TextKey::TeletextElementErrorEmpty,
    TextKey::TeletextElementErrorFields,
    TextKey::TeletextElementErrorFormat,
    TextKey::TeletextElementErrorName,
    TextKey::TeletextElementErrorPageNumber,
    TextKey::TeletextElementErrorStale,
    TextKey::TeletextElementErrorTooLarge,
    TextKey::TeletextElementField,
    TextKey::TeletextElementFieldChooseData,
    TextKey::TeletextElementFieldData,
    TextKey::TeletextElementFieldLinks,
    TextKey::TeletextElementFieldLinksHelp,
    TextKey::TeletextElementFieldMarkerTip,
    TextKey::TeletextElementFieldMarkerTipTitle,
    TextKey::TeletextElementFieldPosition,
    TextKey::TeletextElementFieldsCutHelp,
    TextKey::TeletextElementFile,
    TextKey::TeletextElementFileFormatsHelp,
    TextKey::TeletextElementFileHelp,
    TextKey::TeletextElementFileName,
    TextKey::TeletextElementHeaderRowHelp,
    TextKey::TeletextElementLevel1PreviewNote,
    TextKey::TeletextElementLinked,
    TextKey::TeletextElementNewVersion,
    TextKey::TeletextElementNewVersionHelp,
    TextKey::TeletextElementNoFields,
    TextKey::TeletextElementNotFound,
    TextKey::TeletextElementNotUsed,
    TextKey::TeletextElementOff,
    TextKey::TeletextElementPageNumber,
    TextKey::TeletextElementPreviewAsDesigned,
    TextKey::TeletextElementPreviewWith,
    TextKey::TeletextElementRevision,
    TextKey::TeletextElementSaveDetails,
    TextKey::TeletextElementSaveFieldLinks,
    TextKey::TeletextElementSavedDetails,
    TextKey::TeletextElementSavedFields,
    TextKey::TeletextElementSavedReplaced,
    TextKey::TeletextElementSavedUploaded,
    TextKey::TeletextElementShowPreview,
    TextKey::TeletextElementSourceChannelName,
    TextKey::TeletextElementSourceChannelNumber,
    TextKey::TeletextElementSourceDate,
    TextKey::TeletextElementSourceFormat,
    TextKey::TeletextElementSourceNextStart,
    TextKey::TeletextElementSourceNextTitle,
    TextKey::TeletextElementSourceNowStart,
    TextKey::TeletextElementSourceNowTitle,
    TextKey::TeletextElementSourceStatic,
    TextKey::TeletextElementSourceTime,
    TextKey::TeletextElementSourceUnset,
    TextKey::TeletextElementStaticTextPlaceholder,
    TextKey::TeletextElementStepPutOnChannel,
    TextKey::TeletextElementStepUploaded,
    TextKey::TeletextElementSteps,
    TextKey::TeletextElementSubpage,
    TextKey::TeletextElementSubpageCycle,
    TextKey::TeletextElementSubpageCycleHelp,
    TextKey::TeletextElementSuggestedPageNumber,
    TextKey::TeletextElementSuggestedPageNumberHelp,
    TextKey::TeletextElementUpdatedAt,
    TextKey::TeletextElementUploadNewVersion,
    TextKey::TeletextElementUsageEmpty,
    TextKey::TeletextElementUsedOn,
    TextKey::TeletextElementUsedOnHelp,
    TextKey::TeletextElementWarningEnhancements,
    TextKey::TeletextElementWarningExtraPages,
    TextKey::TeletextElementWarningLanguage,
    TextKey::TeletextElementWarningSkippedRecords,
    TextKey::TeletextElementWarningSubpages,
    TextKey::AnalysisJson,
    TextKey::ArchivePath,
    TextKey::Bitrate,
    TextKey::Completed,
    TextKey::ContinuityFindings,
    TextKey::Failed,
    TextKey::InternalMpegTs,
    TextKey::MpegTsTroubleshooting,
    TextKey::NotApplicable,
    TextKey::NotAvailable,
    TextKey::PcrFindings,
    TextKey::Pids,
    TextKey::PublicMpegTs,
    TextKey::RawSampleArchived,
    TextKey::Report,
    TextKey::RetainRawSample,
    TextKey::RunId,
    TextKey::SampleBytes,
    TextKey::SampleUrl,
    TextKey::Services,
    TextKey::StandardError,
    TextKey::StandardOutput,
    TextKey::Status,
    TextKey::Summary,
    TextKey::TsdDuckVersion,
];

pub fn selected_count(count: usize) -> String {
    languages_for(use_i18n()).selected_count(count)
}

pub fn item_count(count: u64) -> String {
    languages_for(use_i18n()).item_count(count)
}

pub fn element_group_count(value: usize, one: TextKey, many: TextKey) -> String {
    languages_for(use_i18n()).element_group_count(value, one, many)
}

pub fn range_of(start: u32, end: u32, total: u64) -> String {
    languages_for(use_i18n()).range_of(start, end, total)
}

pub fn playout_reset_prompt(channel: &str, schedule: &str) -> String {
    languages_for(use_i18n()).playout_reset_prompt(channel, schedule)
}

pub fn match_status(matched: u64, total: u64) -> String {
    languages_for(use_i18n()).match_status(matched, total)
}

pub fn rows_per_page(page_size: u32) -> String {
    languages_for(use_i18n()).rows_per_page(page_size)
}

pub fn page_of(page: u32, total: u32) -> String {
    languages_for(use_i18n()).page_of(page, total)
}

pub fn save_failed(error: impl std::fmt::Display) -> String {
    languages_for(use_i18n()).save_failed(&error)
}

pub fn delete_failed(error: impl std::fmt::Display) -> String {
    languages_for(use_i18n()).delete_failed(&error)
}

pub fn empty_trash_failed(error: impl std::fmt::Display) -> String {
    languages_for(use_i18n()).empty_trash_failed(&error)
}

pub fn search_count(total: u32, label: &'static str) -> String {
    languages_for(use_i18n()).search_count(total, label)
}

pub fn selected_items_count(count: usize) -> String {
    languages_for(use_i18n()).selected_items_count(count)
}

pub fn delete_selected_count(count: usize) -> String {
    languages_for(use_i18n()).delete_selected_count(count)
}

pub fn deleted_items_from_database(count: u64) -> String {
    languages_for(use_i18n()).deleted_items_from_database(count)
}

pub fn season_display_name(number: i64) -> String {
    languages_for(use_i18n()).season_display_name(number)
}

pub fn episode_display_subtitle(
    show_title: Option<&str>,
    season_number: Option<i64>,
    episode_number: Option<i64>,
) -> Option<String> {
    episode_display_subtitle_text(use_i18n(), show_title, season_number, episode_number)
}

pub fn episode_display_subtitle_text(
    language: UiLanguage,
    show_title: Option<&str>,
    season_number: Option<i64>,
    episode_number: Option<i64>,
) -> Option<String> {
    if !matches!(
        (season_number, episode_number),
        (Some(season), Some(episode)) if season >= 0 && episode > 0
    ) {
        let unnumbered = text(language, TextKey::Unnumbered);
        let show = show_title.unwrap_or_default().trim();
        return Some(if show.is_empty() {
            unnumbered.to_owned()
        } else {
            format!("{show} - {unnumbered}")
        });
    }
    languages_for(language).episode_display_subtitle(show_title, season_number, episode_number)
}

pub fn media_item_fallback_label(id: i64) -> String {
    languages_for(use_i18n()).media_item_fallback_label(id)
}

pub fn schedule_item_fallback_label(id: i64) -> String {
    languages_for(use_i18n()).schedule_item_fallback_label(id)
}

pub fn schedule_error_message(error: impl std::fmt::Display) -> String {
    let message = error.to_string();
    if message.contains("graphics attachment variables") || message.contains("graphics-variables") {
        return tr(TextKey::GraphicsItemVariablesInvalid).to_owned();
    }
    languages_for(use_i18n()).schedule_error_message(&message)
}

pub fn schedule_error_text(language: UiLanguage, error: &str) -> String {
    languages_for(language).schedule_error_message(error)
}

pub fn scheduling_content_error_message(error: impl std::fmt::Display) -> String {
    let message = error.to_string();
    if message.contains("graphics attachment variables") || message.contains("graphics-variables") {
        return tr(TextKey::GraphicsItemVariablesInvalid).to_owned();
    }
    languages_for(use_i18n()).scheduling_content_error_message(&message)
}

pub fn scheduling_content_error_text(language: UiLanguage, error: &str) -> String {
    languages_for(language).scheduling_content_error_message(error)
}

pub fn watermark_error_message(error: impl std::fmt::Display) -> String {
    let message = error.to_string();
    watermark_error_text(use_i18n(), &message)
}

pub fn watermark_error_text(language: UiLanguage, error: &str) -> String {
    languages_for(language).watermark_error_message(&unwrap_server_function_error(error))
}

pub fn graphics_element_error_message(error: impl std::fmt::Display) -> String {
    let error = error.to_string();
    let key = if error.contains("name_required") {
        TextKey::NameRequired
    } else if error.contains("name_too_long") {
        TextKey::GraphicsElementNameTooLong
    } else if error.contains("text_required") {
        TextKey::TextTemplateRequired
    } else if error.contains("text_too_long") {
        TextKey::TextTemplateTooLong
    } else if error.contains("metadata_refresh_interval_out_of_range") {
        TextKey::GraphicsMetadataRefreshBounds
    } else if error.contains("refresh_interval_out_of_range") {
        TextKey::RefreshPeriodBounds
    } else if error.contains("reload_interval_out_of_range") {
        TextKey::ReloadFrameIntervalBounds
    } else if error.contains("graphics_element_not_found") {
        TextKey::GraphicsElementNotFound
    } else if error.contains("graphics_element_not_text") {
        TextKey::GraphicsElementNotText
    } else if error.contains("graphics_element_config_invalid") {
        TextKey::GraphicsElementConfigInvalid
    } else {
        TextKey::GraphicsElementSaveFailed
    };
    tr(key).to_owned()
}

pub fn log_level_label(level: &str) -> String {
    log_level_text(use_i18n(), level)
}

pub fn log_level_text(language: UiLanguage, level: &str) -> String {
    let key = match level {
        "Debug" => TextKey::Debug,
        "Information" => TextKey::Information,
        "Warning" => TextKey::Warning,
        "Error" => TextKey::Error,
        "Fatal" => TextKey::Fatal,
        _ => return level.to_owned(),
    };

    text(language, key).to_owned()
}

pub fn channel_streaming_mode_label(mode: i32) -> String {
    languages_for(use_i18n()).channel_streaming_mode_label(mode)
}

pub fn channel_language_label(code: &str) -> String {
    let language = use_i18n();
    super::i18n_media::display_name(language, code).map_or_else(
        || languages_for(language).channel_language_label(code),
        str::to_owned,
    )
}

pub(crate) fn playlist_group_name(language: UiLanguage, name: &str, is_system: bool) -> &str {
    if is_system && name == "Add-on Lists" {
        text(language, TextKey::AddonMediaLists)
    } else {
        name
    }
}

pub(crate) fn media_language_name(language: UiLanguage, code: &str, fallback: &str) -> String {
    super::i18n_media::display_name(language, code)
        .unwrap_or(fallback)
        .to_owned()
}

pub fn media_kind_label(kind: i64) -> String {
    media_kind_text(use_i18n(), kind)
}

pub fn media_kind_text(language: UiLanguage, kind: i64) -> String {
    languages_for(language).media_kind_label(kind)
}

pub fn playout_schedule_kind_label(kind: i32) -> String {
    playout_schedule_kind_text(use_i18n(), kind)
}

pub fn playout_schedule_kind_text(language: UiLanguage, kind: i32) -> String {
    languages_for(language).playout_schedule_kind_label(kind)
}

pub fn library_kind_label(kind: &str) -> String {
    library_kind_text(use_i18n(), kind)
}

pub fn library_kind_text(language: UiLanguage, kind: &str) -> String {
    languages_for(language).library_kind_label(kind)
}

pub fn hardware_acceleration_option_text(
    language: UiLanguage,
    label: &str,
    supported: bool,
) -> String {
    let label = if label == "None" {
        text(language, TextKey::None)
    } else {
        label
    };
    languages_for(language).hardware_acceleration_option_label(label, supported)
}

pub fn hardware_acceleration_option_label(label: &str, supported: bool) -> String {
    hardware_acceleration_option_text(use_i18n(), label, supported)
}

pub fn ffmpeg_tonemap_algorithm_label(algorithm: i32) -> String {
    ffmpeg_tonemap_algorithm_text(use_i18n(), algorithm)
}

pub fn ffmpeg_tonemap_algorithm_text(language: UiLanguage, algorithm: i32) -> String {
    languages_for(language).ffmpeg_tonemap_algorithm_label(algorithm)
}

pub fn ffmpeg_output_dynamic_range_label(range: i32) -> String {
    ffmpeg_output_dynamic_range_text(use_i18n(), range)
}

pub fn ffmpeg_output_dynamic_range_text(language: UiLanguage, range: i32) -> String {
    languages_for(language).ffmpeg_output_dynamic_range_label(range)
}

pub fn ffmpeg_loudness_mode_label(mode: i32) -> String {
    ffmpeg_loudness_mode_text(use_i18n(), mode)
}

pub fn ffmpeg_loudness_mode_text(language: UiLanguage, mode: i32) -> String {
    languages_for(language).ffmpeg_loudness_mode_label(mode)
}

pub fn ffmpeg_profile_video_format_label(format: i32, hardware_acceleration: i32) -> String {
    ffmpeg_profile_video_format_text(use_i18n(), format, hardware_acceleration)
}

pub fn ffmpeg_profile_video_format_text(
    language: UiLanguage,
    format: i32,
    hardware_acceleration: i32,
) -> String {
    languages_for(language).ffmpeg_profile_video_format_label(format, hardware_acceleration)
}

pub fn ffmpeg_profile_audio_format_label(format: i32) -> String {
    ffmpeg_profile_audio_format_text(use_i18n(), format)
}

pub fn ffmpeg_profile_audio_format_text(language: UiLanguage, format: i32) -> String {
    languages_for(language).ffmpeg_profile_audio_format_label(format)
}

pub fn ffmpeg_profile_error_message(error: impl std::fmt::Display) -> String {
    let message = error.to_string();
    ffmpeg_profile_error_text(use_i18n(), &message)
}

pub fn ffmpeg_profile_error_text(language: UiLanguage, error: &str) -> String {
    let key = if error.contains("ffmpeg-profile-delete-default") {
        Some(TextKey::ProfileDeleteDefault)
    } else if error.contains("ffmpeg-profile-delete-in-use") {
        Some(TextKey::ProfileDeleteInUse)
    } else if error.contains("ffmpeg-profile-delete-failed") {
        Some(TextKey::ProfileDeleteFailed)
    } else {
        None
    };
    key.map_or_else(
        || languages_for(language).ffmpeg_profile_error_message(error),
        |key| text(language, key).to_owned(),
    )
}

pub fn settings_error_text(language: UiLanguage, error: &str) -> String {
    let message = unwrap_server_function_error(error);
    if message.starts_with("invalid events_per_file: ")
        || message.starts_with("invalid retained_files: ")
    {
        return text(language, TextKey::InvalidLogRotationLimits).to_owned();
    }
    if message == text(UiLanguage::English, TextKey::HdhrDisabledByJwt) {
        return text(language, TextKey::HdhrDisabledByJwt).to_owned();
    }
    languages_for(language).settings_error_message(error)
}

pub fn media_action_error_text(language: UiLanguage, error: &str) -> String {
    languages_for(language).media_action_error_message(error)
}

pub fn filler_error_message(error: impl std::fmt::Display) -> String {
    let message = error.to_string();
    languages_for(use_i18n()).filler_error_message(&message)
}

pub fn filler_error_text(language: UiLanguage, error: &str) -> String {
    languages_for(language).filler_error_message(error)
}

pub fn media_browser_error_message(error: impl std::fmt::Display) -> String {
    let message = error.to_string();
    languages_for(use_i18n()).media_browser_error_message(&message)
}

pub fn media_browser_error_text(language: UiLanguage, error: &str) -> String {
    languages_for(language).media_browser_error_message(error)
}

pub fn search_query_error_message(error: impl std::fmt::Display) -> String {
    search_query_error_text(use_i18n(), &error.to_string())
}

pub fn search_query_error_text(language: UiLanguage, error: &str) -> String {
    let message = unwrap_server_function_error(error);
    let key = if message.ends_with("search_query.required")
        || message.ends_with("search query is required")
    {
        TextKey::SearchQueryRequired
    } else if message.ends_with("search_query.rule_required")
        || message.ends_with("every search rule needs a field and value")
    {
        TextKey::SearchRuleValueRequired
    } else if message.ends_with("search_query.group_required") {
        TextKey::SearchGroupRequired
    } else if message.ends_with("search_query.wildcard_required") {
        TextKey::SearchWildcardRequired
    } else if message.ends_with("Saved search name is required") {
        TextKey::SavedSearchNameRequired
    } else if message.ends_with("Saved search name must be 80 characters or less") {
        TextKey::SavedSearchNameTooLong
    } else if message.ends_with("Saved search name must be unique") {
        TextKey::SavedSearchNameUnique
    } else {
        return languages_for(language).media_browser_error_message(&message);
    };
    languages_for(language).text(key).to_owned()
}

pub fn media_source_error_message(error: impl std::fmt::Display) -> String {
    let message = error.to_string();
    media_source_error_text(use_i18n(), &message)
}

pub fn media_source_error_text(language: UiLanguage, error: &str) -> String {
    let message = unwrap_server_function_error(error);
    match message.as_str() {
        "discover media server is unavailable: Check the server address, API key and library access."
        | "Check the server address, API key and library access." => {
            return text(language, TextKey::MediaServerDiscoveryFailed).to_owned();
        }
        "invalid address: is required" => return text(language, TextKey::AddressRequired).to_owned(),
        "invalid api_key: is required" => return text(language, TextKey::ApiKeyRequired).to_owned(),
        _ => {}
    }
    if let Some(id) = message
        .strip_prefix("Local library ")
        .and_then(|s| s.strip_suffix(" was not found"))
        .and_then(|s| s.parse::<i64>().ok())
    {
        return text(language, TextKey::LocalLibraryNotFound).replace("{id}", &id.to_string());
    }
    languages_for(language).media_source_error_message(&message)
}

pub fn addon_media_list_error_message(error: impl std::fmt::Display) -> String {
    addon_media_list_error_text(use_i18n(), &error.to_string())
}

/// Only point at an executable declared by this installation. A provider's
/// arbitrary diagnostic must never become a field selector or a path hint.
pub(crate) fn addon_check_error_text(
    language: UiLanguage,
    error: &str,
    executables: &[String],
) -> (String, Option<String>) {
    let Some(diagnostic) = parse_addon_operation_error(error) else {
        return if error.contains(ADDON_OPERATION_ERROR_MARKER) {
            (text(language, TextKey::RequestFailed).to_owned(), None)
        } else {
            (unwrap_server_function_error(error), None)
        };
    };
    if diagnostic.code == ersatzrs_addon_contract::OPERATION_CODE_MISSING_SETTING {
        if let Some(key) = executables.iter().find(|key| {
            diagnostic.message
                == format!(
                    "configured executable {key} is unavailable; check the executable setting"
                )
        }) {
            let help = text(language, TextKey::AddonToolUnavailableHelp);
            return (format!("{key} · {help}"), Some(key.clone()));
        }
    }
    (
        languages_for(language).addon_operation_error_message(&diagnostic.code, ""),
        None,
    )
}

pub fn addon_media_list_error_text(language: UiLanguage, error: &str) -> String {
    let message = unwrap_server_function_error(error);
    if let Some(diagnostic) = parse_addon_operation_error(&message) {
        languages_for(language).addon_operation_error_message(&diagnostic.code, &diagnostic.message)
    } else {
        languages_for(language).addon_media_list_error_message(&message)
    }
}

fn unwrap_server_function_error(error: &str) -> String {
    // Server functions wrap a repository failure in transport plumbing, while
    // the localized messages match the repository wording.
    let error = error.trim();
    error
        .strip_prefix("error running server function: ")
        .unwrap_or(error)
        .to_owned()
}

fn parse_addon_operation_error(error: &str) -> Option<AddonOperationError> {
    let (_, json) = error.rsplit_once(ADDON_OPERATION_ERROR_MARKER)?;
    let diagnostic = serde_json::from_str::<AddonOperationError>(json.trim()).ok()?;
    diagnostic.validate().ok()?;
    Some(diagnostic)
}

pub fn upload_error_text(language: UiLanguage, error: &str) -> String {
    languages_for(language).upload_error_message(error)
}

pub fn emptied_trash_count(count: u64) -> String {
    languages_for(use_i18n()).emptied_trash_count(count)
}

pub fn select_collection_to_add_selected_items(count: usize) -> String {
    languages_for(use_i18n()).select_collection_to_add_selected_items(count)
}

pub fn select_playlist_to_add_selected_items(count: usize) -> String {
    languages_for(use_i18n()).select_playlist_to_add_selected_items(count)
}

pub fn added_items_to_collection(count: u64) -> String {
    languages_for(use_i18n()).added_items_to_collection(count)
}

pub fn added_items_to_playlist(count: usize) -> String {
    languages_for(use_i18n()).added_items_to_playlist(count)
}

pub fn add_to_collection_failed(error: impl std::fmt::Display) -> String {
    languages_for(use_i18n()).add_to_collection_failed(&error)
}

pub fn add_to_playlist_failed(error: impl std::fmt::Display) -> String {
    languages_for(use_i18n()).add_to_playlist_failed(&error)
}

pub fn no_media_source_configured(provider: &'static str) -> String {
    languages_for(use_i18n()).no_media_source_configured(provider)
}

pub fn provider_connection_title(provider: &'static str) -> String {
    languages_for(use_i18n()).provider_connection_title(provider)
}

pub fn provider_libraries_title(provider: &'static str) -> String {
    languages_for(use_i18n()).provider_libraries_title(provider)
}

pub fn provider_path_replacements_title(provider: &'static str) -> String {
    languages_for(use_i18n()).provider_path_replacements_title(provider)
}

pub fn provider_path_label(provider: &'static str) -> String {
    languages_for(use_i18n()).provider_path_label(provider)
}

pub fn health_summary(errors: u32, warnings: u32) -> String {
    languages_for(use_i18n()).health_summary(errors, warnings)
}

const CLASSIC_PLAYOUT_STATE_TITLE: &str = "Classic Playout State";
const SCAN_REFRESH_STATE_TITLE: &str = "Scan Refresh State";
const ARTWORK_CARDINALITY_TITLE: &str = "Artwork Cardinality";
const HLS_LIVE_DELIVERY_TITLE: &str = "HLS Live Delivery";
const ADDONS_HEALTH_TITLE: &str = "Add-ons";
const CLASSIC_PLAYOUT_STATE_MESSAGE_PREFIX: &str = "Classic playout state needs attention for: ";
const CLASSIC_PLAYOUT_STATE_MESSAGE_SUFFIX: &str = ". Check programme times and saved continuation state. Refresh requires a verified programme boundary and complete checkpoint; unsafe requests leave published programmes unchanged.";
const CLASSIC_PLAYOUT_STATE_LEGACY_SUFFIX: &str = ". Use Reset Playout for legacy or incompatible state; Refresh never clears a window without a complete checkpoint.";
const SCAN_REFRESH_STATE_MESSAGE_PREFIX: &str = "Scan refresh state needs attention: ";
const SCAN_REFRESH_UNRESOLVED_RESOLUTION_SEPARATOR: &str = " unresolved impact resolution(s), ";
const SCAN_REFRESH_STALE_RESOLUTION_SEPARATOR: &str = " stale impact resolution(s), ";
const SCAN_REFRESH_FAILED_INTENT_SEPARATOR: &str = " failed playout refresh intent(s), and ";
const SCAN_REFRESH_STALE_INTENT_SUFFIX: &str = " stale playout refresh intent(s). Review scanner and scheduling logs, then retry the affected scan or playout refresh.";
const ARTWORK_CARDINALITY_MESSAGE_PREFIX: &str = "Artwork cardinality needs attention: ";
const ARTWORK_CARDINALITY_SHOW_SEPARATOR: &str = " duplicate show artwork row(s), ";
const ARTWORK_CARDINALITY_SEASON_SEPARATOR: &str = " duplicate season artwork row(s), and ";
const ARTWORK_CARDINALITY_EPISODE_SEPARATOR: &str =
    " duplicate episode artwork row(s); projected television counts are ";
const ARTWORK_CARDINALITY_PUBLISHED_SEPARATOR: &str = " published add-on list episode item(s), ";
const ARTWORK_CARDINALITY_PROJECTION_SEPARATOR: &str = " projection row(s), ";
const ARTWORK_CARDINALITY_DISTINCT_SEPARATOR: &str = " distinct projected episode(s), ";
const ARTWORK_CARDINALITY_COMPLETE_SEPARATOR: &str = " complete hierarchy projection(s), and ";
const ARTWORK_CARDINALITY_HIERARCHY_SUFFIX: &str =
    " hierarchy episode(s). Refresh or republish the affected add-on television lists.";
const HLS_LIVE_DELIVERY_RECENT_SEPARATOR: &str =
    " channel(s) delivered live HLS media slower than wall time in the last ";
const HLS_LIVE_DELIVERY_ACTIVE_SEPARATOR: &str = " minutes; ";
const HLS_LIVE_DELIVERY_FALLBACK_SEPARATOR: &str = " had not recovered when last observed; ";
const HLS_LIVE_DELIVERY_FALLBACK_HOURS_SEPARATOR: &str =
    " channel(s) are using a verified software-encoding and/or lower-quality fallback for up to ";
const HLS_LIVE_DELIVERY_SUFFIX: &str = " hours. Review the streaming logs and run the delivery-aware TSDuck playback gate before changing provider settings.";

pub fn health_check_title(title: &str) -> String {
    health_check_title_text(use_i18n(), title)
}

/// Localize static teletext configuration outcomes without displaying payloads.
pub fn teletext_admin_error_text(language: UiLanguage, code: &str) -> &'static str {
    let key = match unwrap_server_function_error(code).as_str() {
        "conflict" => TextKey::TeletextAdminConflict,
        "unavailable" | "storage" => TextKey::TeletextAdminUnavailable,
        "wrong-addon" => TextKey::TeletextAdminWrongAddon,
        "missing-profile" => TextKey::ProfileNotFound,
        "deleted-profile" => TextKey::TeletextProfileDeleted,
        "limit" => TextKey::TeletextAdminLimit,
        "invalid-authoring" => TextKey::TeletextInvalidAuthoringFile,
        "invalid-output" => TextKey::TeletextInvalidOutputFile,
        "policy-exists" => TextKey::TeletextCapacityExists,
        "scope-unconfirmed" => TextKey::TeletextCapacityScopeUnconfirmed,
        _ => TextKey::TeletextAdminInvalid,
    };
    text(language, key)
}

/// Configuration eligibility is separate from page validation and live output.
pub fn teletext_profile_availability_text(
    language: UiLanguage,
    availability: &str,
) -> &'static str {
    let key = match availability {
        "configured" => TextKey::TeletextProfileConfigured,
        "missing-installation" => TextKey::TeletextProfileMissingInstallation,
        "disabled-installation" => TextKey::TeletextProfileDisabledInstallation,
        "incompatible-installation" => TextKey::TeletextProfileIncompatibleInstallation,
        "invalid-settings" => TextKey::TeletextProfileInvalidSettings,
        "deleted-profile" => TextKey::TeletextProfileDeleted,
        "stale-installation" => TextKey::TeletextProfileStaleInstallation,
        _ => TextKey::TeletextAdminUnavailable,
    };
    text(language, key)
}

pub fn health_check_title_text(language: UiLanguage, title: &str) -> String {
    let key = match title {
        CLASSIC_PLAYOUT_STATE_TITLE => TextKey::ClassicPlayoutState,
        "Scripted Playout State" => TextKey::ScriptedPlayoutState,
        "Block Playout State" => TextKey::BlockPlayoutState,
        "YAML Playout State" => TextKey::YamlPlayoutState,
        "External JSON Playout State" => TextKey::ExternalJsonPlayoutState,
        SCAN_REFRESH_STATE_TITLE => TextKey::ScanRefreshState,
        "Jellyfin stream indexes" => TextKey::JellyfinStreamIndexesTitle,
        "Subtitle Encoding" => TextKey::SubtitleEncoding,
        "Subtitle Cleanup" => TextKey::SubtitleCleanup,
        "Artwork Orphans" => TextKey::ArtworkOrphans,
        ARTWORK_CARDINALITY_TITLE => TextKey::ArtworkCardinality,
        HLS_LIVE_DELIVERY_TITLE => TextKey::HlsLiveDelivery,
        ADDONS_HEALTH_TITLE => TextKey::Addons,
        "Playback Data Access" => TextKey::PlaybackDataAccessTitle,
        "Scanner worker" => TextKey::ScanWorkerTitle,
        "Teletext decoding" => TextKey::TeletextDecoderTitle,
        "Custom teletext fields" => TextKey::TeletextFieldHealthTitle,
        "Teletext work configuration" => TextKey::TeletextWorkTitle,
        "Teletext guide maintenance" => TextKey::TeletextGuideMaintenanceTitle,
        "Teletext output configuration" => TextKey::TeletextOutputTitle,
        "Teletext authoring configuration" => TextKey::TeletextAuthoringHealthTitle,
        "Next Runtime Availability" => TextKey::NextRuntimeAvailability,
        "Channel Packages" => TextKey::ChannelPackageHealth,
        "Channel programming" => TextKey::ChannelProgramming,
        "JavaScript Audio Selection" => TextKey::JavascriptAudioSelectionTitle,
        "Add-on list disk usage" => TextKey::AddonListDiskUsageTitle,
        "Database Migration" => TextKey::HealthDatabaseMigration,
        "Database Migration Checksum" => TextKey::HealthDatabaseMigrationChecksum,
        "ErsatzTV Downgrade" => TextKey::HealthDowngrade,
        "Dynamic Text Graphics" => TextKey::HealthDynamicText,
        "Empty Schedule" => TextKey::HealthEmptySchedule,
        "Episode Metadata" => TextKey::HealthEpisodeMetadata,
        "FFmpeg Capabilities" => TextKey::HealthFfmpegCapabilities,
        "FFmpeg Reports" => TextKey::HealthFfmpegReports,
        "FFmpeg Version" => TextKey::HealthFfmpegVersion,
        "Hardware Graph Capability" => TextKey::HealthHardwareGraph,
        "Video-jukebox requests" => TextKey::HealthJukeboxRequests,
        "Local television identity" => TextKey::HealthLocalTv,
        "Mirror Channels" => TextKey::HealthMirrorChannels,
        "Movie Metadata" => TextKey::HealthMovieMetadata,
        "Pinned Stream Selection" => TextKey::HealthPinnedStreams,
        "Provider Connectivity" => TextKey::HealthProviderConnectivity,
        "Remote Stream add-on readiness" => TextKey::HealthRemoteAddonReadiness,
        "Remote Stream schedule compatibility" => TextKey::HealthRemoteScheduleCompatibility,
        "Search Projection" => TextKey::HealthSearchProjection,
        "Source Orientation" => TextKey::HealthSourceOrientation,
        "SQLite Connection Defaults" => TextKey::HealthSqliteDefaults,
        "TSDuck MPEG-TS Troubleshooting" => TextKey::HealthTsduck,
        "VAAPI Device" => TextKey::HealthVaapiDevice,
        "Zero Duration" => TextKey::HealthZeroDuration,
        "File Not Found" => TextKey::FileNotFound,
        "Hardware Acceleration" => TextKey::HardwareAcceleration,
        "FFmpeg Runtime" => TextKey::FfmpegRuntime,
        "Output Dynamic Range" => TextKey::OutputDynamicRange,
        "Remote Streams" => TextKey::RemoteStreams,
        "Remote Stream playlists" => TextKey::RemoteStreamPlaylists,
        "VAAPI Driver" => TextKey::VaapiDriver,
        "Unavailable" => TextKey::Unavailable,
        "Add-on media lists" => TextKey::AddonMediaLists,
        _ => return title.to_owned(),
    };
    text(language, key).to_owned()
}

pub fn health_check_message(title: &str, message: &str, brief_message: &str) -> String {
    health_check_message_text(use_i18n(), title, message, brief_message)
}

/// Offline recovery command template; the operator supplies the configured path.
pub const ADDON_TOOL_OFFLINE_RECOVERY_COMMAND: &str = "./ersatzrs-web --recover-addon-tool --tool-path \"<absolute-executable-path>\" --confirm-all-processes-stopped";

/// Static remediation for bounded maintenance diagnostics, never provider prose.
pub fn addon_tool_maintenance_diagnostic(code: Option<&str>) -> Option<TextKey> {
    code.map(|code| match code {
        "unsupported_installation" => TextKey::AddonToolManualHelp,
        "version_probe_failed" => TextKey::AddonToolVersionHelp,
        "tool_unavailable" => TextKey::AddonToolUnavailableHelp,
        "tool-busy" => TextKey::AddonToolBusyHelp,
        "tool-cleanup-required" => TextKey::AddonToolCleanupHelp,
        _ => TextKey::AddonToolFailedHelp,
    })
}

/// Localize a provider-owned readiness warning without inspecting provider prose.
pub fn addon_check_message(
    code: Option<&str>,
    message: &str,
    tool_update: Option<&ersatzrs_addon_contract::AddonToolUpdateWarning>,
) -> String {
    addon_check_message_text(use_i18n(), code, message, tool_update)
}

fn addon_check_message_text(
    language: UiLanguage,
    code: Option<&str>,
    message: &str,
    tool_update: Option<&ersatzrs_addon_contract::AddonToolUpdateWarning>,
) -> String {
    if code == Some("tool-update-failed-stale") {
        let warning = text(language, TextKey::AddonToolUpdateFailedStale);
        match tool_update.filter(|details| details.validate().is_ok()) {
            Some(details) => format!(
                "{} {warning}",
                text(language, TextKey::AddonToolUpdateVersions)
                    .replace("{program}", &details.program)
                    .replace("{installed}", &details.installed_version)
                    .replace("{latest}", &details.latest_version)
            ),
            None => warning.to_owned(),
        }
    } else {
        message.to_owned()
    }
}

fn addon_list_disk_usage_line(language: UiLanguage, line: &str) -> Option<String> {
    if line
        == "Add-on list disk usage could not be measured completely. Check storage access and retry the health check."
    {
        return Some(text(language, TextKey::AddonListDiskUsageUnavailable).to_owned());
    }
    if line == "Add-on list disk usage could not be measured." {
        return Some(text(language, TextKey::AddonListDiskUsageUnavailableBrief).to_owned());
    }
    let (scope, usage) = line.split_once(": ")?;
    let (used, limit) = usage
        .strip_suffix(" GB.")?
        .split_once(" GB used; warning at ")?;
    // Only the persisted check's numeric wire shape is interpolated. Unknown
    // future diagnostic text retains the same untranslated fallback as other checks.
    let (whole, fraction) = used.split_once('.')?;
    whole.parse::<u64>().ok()?;
    if fraction.len() != 3 || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    limit.parse::<u32>().ok()?;
    let (key, id) = if scope == "Combined" {
        (TextKey::AddonListsCombinedDiskUsageLine, None)
    } else {
        let id = scope.strip_prefix("List #")?.parse::<i64>().ok()?;
        if id <= 0 {
            return None;
        }
        (TextKey::AddonListDiskUsageLine, Some(id))
    };
    let localized = text(language, key)
        .replace("{used}", used)
        .replace("{limit}", limit);
    Some(id.map_or_else(
        || localized.clone(),
        |id| localized.replace("{id}", &id.to_string()),
    ))
}

fn tool_maintenance_health_message(language: UiLanguage, message: &str) -> String {
    message
        .split("; ")
        .map(|part| {
            // This is host-authored framing around validated structured fields,
            // never a parser for provider diagnostic prose.
            if let Some((addon, details)) =
                part.split_once(" last reported warning readiness (tool-update-failed-stale): ")
            {
                let details =
                    serde_json::from_str::<ersatzrs_addon_contract::AddonToolUpdateWarning>(
                        details,
                    )
                    .ok();
                return format!(
                    "{addon}: {}",
                    addon_check_message_text(
                        language,
                        Some("tool-update-failed-stale"),
                        "",
                        details.as_ref()
                    )
                );
            }
            if let Some(addon) =
                part.strip_suffix(" last reported warning readiness (tool-update-failed-stale)")
            {
                return format!(
                    "{addon}: {}",
                    text(language, TextKey::AddonToolUpdateFailedStale)
                );
            }
            let Some((tool, code)) = part
                .strip_prefix("Tool maintenance ")
                .and_then(|value| value.split_once(": "))
            else {
                return part.to_owned();
            };
            let key = addon_tool_maintenance_diagnostic(Some(code))
                .unwrap_or(TextKey::AddonToolFailedHelp);
            let instruction = format!(
                "{} {tool}: {}",
                text(language, TextKey::AddonToolMaintenance),
                text(language, key)
            );
            if code == "tool-cleanup-required" {
                format!("{instruction}\n{ADDON_TOOL_OFFLINE_RECOVERY_COMMAND}")
            } else {
                instruction
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn javascript_audio_health_message(language: UiLanguage, message: &str, brief: &str) -> String {
    if brief == "No selector failures recorded" {
        return text(language, TextKey::JavascriptAudioSelectionHealthy).to_owned();
    }
    message
        .split_whitespace()
        .next()
        .and_then(|value| value.parse::<u64>().ok())
        .map_or_else(
            || message.to_owned(),
            |count| {
                text(language, TextKey::JavascriptAudioSelectionFailures)
                    .replace("{count}", &count.to_string())
            },
        )
}

fn static_health_message(
    language: UiLanguage,
    title: &str,
    message: &str,
    brief: &str,
) -> Option<&'static str> {
    for (check, key) in [
        (
            "SQLite Connection Defaults",
            TextKey::HealthSqliteDefaultsOk,
        ),
        ("Search Projection", TextKey::HealthSearchProjectionOk),
        ("Channel programming", TextKey::ChannelProgrammingPending),
        ("Channel programming", TextKey::ChannelProgrammingFeed),
        ("Channel programming", TextKey::ChannelProgrammingUnresolved),
        (
            "Channel programming",
            TextKey::ChannelProgrammingPublication,
        ),
    ] {
        if title == check && message == text(UiLanguage::English, key) {
            return Some(text(language, key));
        }
    }
    let key = match (title, message, brief) {
        (
            "Channel Packages",
            "A channel package logo or graphic is missing. Check the linked channel artwork and graphics.",
            _,
        ) => TextKey::ChannelPackageArtworkMissing,
        ("Channel Packages", "Missing channel package artwork", _) => {
            TextKey::ChannelPackageArtworkMissingBrief
        }
        ("FFmpeg Capabilities", _, "AV1 output requires native HLS") => {
            TextKey::Av1OutputCompatibility
        }
        (
            "Next Runtime Availability",
            "Next configuration overlay is unavailable or invalid",
            _,
        ) => TextKey::NextOverlayInvalid,
        (
            "Next Runtime Availability",
            "Next configuration overlay needs a supported version URI (0.1.0 or 0.1.1); review copy settings before upgrading an older overlay",
            _,
        ) => TextKey::NextOverlaySchema,
        ("Next Runtime Availability", "Next configuration overlay validation is incomplete", _) => {
            TextKey::NextOverlayIncomplete
        }
        ("Next Runtime Availability", "Next runtime session controls could not be verified; enabled Next channels require a qualified runtime with idle timeout and startup buffering support", _) => TextKey::NextSessionContract,
        ("Next Runtime Availability", "Next runtime session controls are unavailable", _) => TextKey::NextSessionContractBrief,
        _ => return None,
    };
    Some(text(language, key))
}

// Accept legacy cached results as well as newly generated ErsatzRS messages.
// Match only the known health clauses; preserve sample paths and unknown prose.
fn unavailable_health_message(language: UiLanguage, message: &str) -> Option<String> {
    fn clause(language: UiLanguage, message: &str) -> Option<String> {
        let (count, rest) = message.strip_prefix("There are ")?.split_once(' ')?;
        count.parse::<u64>().ok()?;
        let (key, items) = if let Some(items) = rest
            .strip_prefix("items that are unavailable because ErsatzRS cannot find them on disk, including the following: ")
            .or_else(|| rest.strip_prefix("items that are unavailable because ErsatzTV cannot find them on disk, including the following: "))
        {
            (TextKey::UnavailableLocalMediaMessage, items)
        } else {
            (TextKey::UnavailableRemoteStreamsMessage, rest.strip_prefix(
                "Remote Streams that are unavailable because their provider reports them as not playable, including the following: ",
            )?)
        };
        Some(
            text(language, key)
                .replace("{count}", count)
                .replace("{items}", items),
        )
    }

    if let Some((local, remote)) = message.rsplit_once(" There are ") {
        let remote = format!("There are {remote}");
        if let (Some(local), Some(remote)) = (clause(language, local), clause(language, &remote)) {
            return Some(format!("{local} {remote}"));
        }
    }
    clause(language, message)
}

pub fn external_json_help(key: TextKey) -> String {
    external_json_help_text(use_i18n(), key)
}

fn external_json_help_text(language: UiLanguage, key: TextKey) -> String {
    text(language, key)
        .replace("{continue}", text(language, TextKey::ContinuePlayout))
        .replace("{refresh}", text(language, TextKey::RefreshPlayout))
        .replace("{reset}", text(language, TextKey::ResetPlayout))
}

// Match only the two static readiness clauses emitted by the infra check.
// Unknown diagnostics and existing timeline-rejection details remain intact.
fn scripted_teletext_health_message(language: UiLanguage, message: &str) -> Option<String> {
    let mut recognized = false;
    let localized = message.lines().map(|line| {
        let Some((channel, reason)) = line.strip_prefix("Scripted teletext interval for channel ")
            .and_then(|value| value.split_once(": ")) else {
            return line.to_owned();
        };
        if channel.is_empty() || channel.len() > 19
            || !channel.bytes().all(|byte| byte.is_ascii_digit())
            || !channel.parse::<i64>().is_ok_and(|id| id > 0 && id.to_string() == channel)
        {
            return line.to_owned();
        }
        let key = match reason {
            "active override is unavailable; the published timeline is retained." => TextKey::ScriptedTeletextOverrideUnavailable,
            "scoped native generation is not available; the published timeline is retained." => TextKey::ScriptedTeletextGenerationUnavailable,
            _ => return line.to_owned(),
        };
        recognized = true;
        text(language, key).replace("{channel}", channel)
    }).collect::<Vec<_>>().join("\n");
    recognized.then_some(localized)
}

fn playout_health_message(language: UiLanguage, title: &str, message: &str) -> Option<String> {
    if title == "External JSON Playout State" {
        return Some(
            message
                .lines()
                .map(|line| {
                    let Some((channel, reason)) = line.rsplit_once(": ") else {
                        return line.to_owned();
                    };
                    let key = match reason {
                        "Direct file updates; no accepted planning baseline." => {
                            TextKey::ExternalJsonDirectHelp
                        }
                        "The source path differs from the accepted planning." => {
                            TextKey::ExternalJsonSourceChangedHelp
                        }
                        "The accepted planning has no future programmes." => {
                            TextKey::ExternalJsonExpiredHelp
                        }
                        "The accepted planning is invalid or unsupported." => {
                            TextKey::ExternalJsonInvalidHelp
                        }
                        "Next does not consume external planning." => TextKey::ExternalJsonNextHelp,
                        _ => return line.to_owned(),
                    };
                    format!("{channel}: {}", external_json_help_text(language, key))
                })
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    if title == "Scripted Playout State" {
        let localized = scripted_teletext_health_message(language, message);
        if message.contains("Scripted timeline rejected:") {
            let guidance = text(language, TextKey::ScriptedTimelineRejected);
            return Some(format!(
                "{guidance}\n{}",
                localized.as_deref().unwrap_or(message)
            ));
        }
        return localized;
    }
    let marker = match title {
        "YAML Playout State" => ": missing or incompatible YAML boundary checkpoint;",
        "Block Playout State" => ": missing or incompatible Block boundary checkpoint;",
        _ => return None,
    };
    let empty = ": no scheduled Block items. Check templates, calendar and source collections, then rebuild the playout.";
    let block = title == "Block Playout State";
    if !(message.contains(marker) || block && message.contains(empty)) {
        return None;
    }
    Some(
        message
            .lines()
            .map(|line| {
                if let Some(channel) = line.strip_suffix(empty).filter(|_| block) {
                    return format!("{channel}: {}", text(language, TextKey::BlockPlayoutEmpty));
                }
                line.split_once(marker).map_or_else(
                    || line.to_owned(),
                    |(channel, _)| {
                        format!(
                            "{channel}: {}",
                            text(language, TextKey::PlayoutContinuityUnavailable)
                        )
                    },
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn addon_list_health_message(
    language: UiLanguage,
    title: &str,
    message: &str,
) -> Option<&'static str> {
    if title != "Add-on media lists" {
        return None;
    }
    let key = match message {
        "Initial add-on selection is awaiting review"
        | "Preview and save the list selection before its first publication or media acquisition." => {
            TextKey::AddonSelectionReviewRequired
        }
        "Automatic publication needs review" | "Automatic processing needs attention" => {
            TextKey::AutoPublicationHeld
        }
        "Media preparation needs process recovery. Confirm prior provider processes have stopped before recovering retained storage and retrying preparation." => {
            TextKey::PreparationProcessRecoveryRequired
        }
        "Media preparation worker is unavailable. Restart the server before retrying preparation." => {
            TextKey::PreparationWorkerUnavailable
        }
        "The add-on options have changed. Review and republish the list or restore a compatible add-on version." => {
            TextKey::AddonOptionSchemaChanged
        }
        "Derived show metadata reached its size limit"
        | "Some episode facets exceed the bounded show metadata union. Episode metadata remains complete." => {
            TextKey::AddonDerivedMetadataLimited
        }
        _ => return None,
    };
    Some(text(language, key))
}

fn scan_and_playback_health_message(
    language: UiLanguage,
    title: &str,
    message: &str,
) -> Option<&'static str> {
    let key = match (title, message) {
        ("Scanner worker", "Scanner worker is unavailable") => TextKey::ScanWorkerUnavailableBrief,
        (
            "Scanner worker",
            "The scan worker is unavailable. New scans cannot run. Check the logs and confirm that any remaining local probe processes have stopped before restarting ErsatzRS.",
        ) => TextKey::ScanWorkerUnavailableHelp,
        ("Playback Data Access", "Legacy MPEG-TS requires at least two active transcode slots") => {
            TextKey::LegacyMpegTsCapacityBrief
        }
        (
            "Playback Data Access",
            "An enabled channel uses the native legacy MPEG-TS mode. Its wrapper and programme encoder require two distinct active transcode slots. Increase the active transcode limit to at least 2, or select another streaming mode.",
        ) => TextKey::LegacyMpegTsCapacityHelp,
        _ => return None,
    };
    Some(text(language, key))
}

fn teletext_work_health_message(language: UiLanguage, message: &str) -> Option<String> {
    match message {
        // Older persisted Health snapshots retain the provider-only spelling.
        value if value == text(UiLanguage::English, TextKey::TeletextSourceStorageInvalid)
            || value == "Provider source storage configuration is invalid or unavailable. Optional provider teletext captions are unavailable; ordinary audio/video playback remains available." => {
            Some(text(language, TextKey::TeletextSourceStorageInvalid).to_owned())
        }
        "Native teletext work is serialized by default. This is not a memory limit or proof that authored pages are ready." => {
            Some(text(language, TextKey::TeletextWorkDefault).to_owned())
        }
        "Teletext work concurrency must be a positive integer. Native teletext operations are unavailable until this setting is corrected." => {
            Some(text(language, TextKey::TeletextWorkInvalid).to_owned())
        }
        _ => {
            let count = message.strip_prefix("The configured limit is ")?
                .strip_suffix(" concurrent native teletext operations. This is not a memory limit or proof that authored pages are ready.")?
                .parse::<u64>().ok().filter(|count|*count>0)?;
            Some(
                text(language, TextKey::TeletextWorkConfigured)
                    .replace("{count}", &count.to_string()),
            )
        }
    }
}

fn teletext_output_health_message(language: UiLanguage, message: &str) -> Option<&'static str> {
    [
        TextKey::TeletextOutputAbsentBrief,
        TextKey::TeletextOutputAbsentHelp,
        TextKey::TeletextOutputConfiguredBrief,
        TextKey::TeletextOutputConfiguredHelp,
        TextKey::TeletextOutputInvalidBrief,
        TextKey::TeletextOutputInvalidHelp,
        TextKey::TeletextOutputUnreadableBrief,
        TextKey::TeletextOutputUnreadableHelp,
    ]
    .into_iter()
    .find(|&key| message == text(UiLanguage::English, key))
    .map(|key| text(language, key))
}

fn teletext_authoring_health_message(language: UiLanguage, message: &str) -> Option<&'static str> {
    [
        TextKey::TeletextAuthoringHealthAbsentBrief,
        TextKey::TeletextAuthoringHealthAbsentDetail,
        TextKey::TeletextAuthoringHealthValidBrief,
        TextKey::TeletextAuthoringHealthValidDetail,
        TextKey::TeletextAuthoringHealthInvalidBrief,
        TextKey::TeletextAuthoringHealthInvalidDetail,
        TextKey::TeletextAuthoringHealthUnreadableBrief,
        TextKey::TeletextAuthoringHealthUnreadableDetail,
    ]
    .into_iter()
    .find(|&key| message == text(UiLanguage::English, key))
    .map(|key| text(language, key))
}

fn teletext_decoder_health_message(language: UiLanguage, message: &str) -> Option<&'static str> {
    let key = match message {
        "DVB subtitle delivery requirements are available. Per-source caption preparation and client display still require validation." => TextKey::TeletextCarriageReady,
        "DVB subtitle delivery is configured but its required FFmpeg support is unavailable. Select a compatible runtime; ordinary playback remains available." => TextKey::TeletextCarriageMissing,
        "A channel has invalid source teletext delivery settings. Review its subtitle delivery choice; ordinary playback remains available." => TextKey::TeletextCarriageInvalid,
        "A channel uses DVB subtitles with an unsupported engine or output. Select native MPEG-TS or change subtitle delivery; ordinary playback remains available." => TextKey::TeletextCarriageOutput,
        "The selected FFmpeg runtime passed teletext page selection, subtitle text and colour bitmap decoding." => {
            TextKey::TeletextDecoderReady
        }
        "Teletext decoding is unavailable. Select an FFmpeg 9 runtime with libzvbi teletext support." => {
            TextKey::TeletextDecoderMissing
        }
        "The teletext decoder lacks required page-selection or rendering options. Select a compatible FFmpeg 9 runtime." => {
            TextKey::TeletextDecoderOptions
        }
        "The teletext decoder check could not finish. Review FFmpeg runtime availability and permissions." => {
            TextKey::TeletextDecoderHelpFailed
        }
        "Teletext page and subtitle text decoding failed. Select a compatible FFmpeg 9 runtime." => {
            TextKey::TeletextDecoderTextFailed
        }
        "The runtime can decode teletext but cannot preserve original Live caption timestamps. Live teletext captions are unavailable; ordinary playback remains available." => TextKey::TeletextDecoderOriginalPtsUnavailable,
        "Teletext colour bitmap decoding failed. Select a compatible FFmpeg 9 runtime." => {
            TextKey::TeletextDecoderBitmapFailed
        }
        _ => return None,
    };
    Some(text(language, key))
}

fn teletext_guide_maintenance_message(language: UiLanguage, message: &str) -> String {
    match message {
        "Automatic guide maintenance requires runtime policy version 4; this check does not activate it." => {
            return text(language, TextKey::TeletextGuideMaintenanceDisabled).to_owned();
        }
        "No registered guide maintenance origins." => {
            return text(language, TextKey::TeletextGuideMaintenanceEmpty).to_owned();
        }
        _ => {}
    }
    localize_guide_maintenance_authorization(language, message)
        .unwrap_or_else(|| text(language, TextKey::TeletextGuideMaintenanceUnavailable).to_owned())
}

fn localize_guide_maintenance_authorization(language: UiLanguage, message: &str) -> Option<String> {
    let Some((base, suffix)) = message.split_once(" Missing Base guide refresh authorization: ")
    else {
        return localize_guide_maintenance_counts(language, message);
    };
    let count = suffix.strip_suffix(". Reprepare the Base guide, request publication and publish explicitly; ordinary audio/video playback remains available.")?;
    if count.is_empty() || !count.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let count = count.parse::<u64>().ok()?;
    if count == 0 || count > i64::MAX.unsigned_abs() {
        return None;
    }
    let base = localize_guide_maintenance_counts(language, base)?;
    let instruction = text(language, TextKey::TeletextGuideMissingAuthorization)
        .replace("{count}", &count.to_string());
    Some(format!("{base} {instruction}"))
}

fn localize_guide_maintenance_counts(language: UiLanguage, message: &str) -> Option<String> {
    let (message, channels) = match message.split_once(" Check guides on channels: ") {
        Some((base, suffix)) => {
            let numbers = suffix.strip_suffix('.')?;
            if numbers.len() > 16 * 18
                || numbers.split(", ").count() > 16
                || !numbers
                    .split(", ")
                    .all(|n| n.len() <= 16 && ersatzrs_domain::is_valid_channel_number(n))
            {
                return None;
            }
            (base, Some(numbers))
        }
        None => (message, None),
    };
    let body = message
        .strip_prefix("Stored guide maintenance: ")?
        .strip_suffix(". This is not stream delivery or client-display evidence.")?
        .replace("; jobs: ", ", ")
        .replace("; ", ", ");
    let fields: Vec<_> = body.split(", ").collect();
    let names = [
        "fresh",
        "stale",
        "unavailable",
        "revoked",
        "needs-review",
        "owned",
        "invalid metadata",
        "incomplete",
    ];
    if fields.len() != names.len() {
        return None;
    }
    let mut result = text(language, TextKey::TeletextGuideMaintenanceSummary).to_owned();
    for (field, name) in fields.into_iter().zip(names) {
        let (key, value) = field.split_once('=')?;
        if key != name {
            return None;
        }
        let localized = if name == "incomplete" {
            text(
                language,
                match value {
                    "true" => TextKey::Yes,
                    "false" => TextKey::No,
                    _ => return None,
                },
            )
            .to_owned()
        } else {
            if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            let count = value.parse::<u16>().ok()?;
            if count > 256 {
                return None;
            }
            count.to_string()
        };
        result = result.replace(&format!("{{{name}}}"), &localized);
    }
    if let Some(numbers) = channels {
        result.push(' ');
        result.push_str(
            &text(language, TextKey::TeletextGuideAttentionChannels).replace("{numbers}", numbers),
        );
    }
    Some(result)
}

fn teletext_field_health_message(language: UiLanguage, message: &str) -> String {
    const SUFFIX: &str = ". The last confirmed delivery has blank dynamic fields because programme data was unavailable. Open the channel's teletext page and check programme data. Other pages and audio/video continue. The warning remains until a later confirmed delivery recovers the fields.";
    if message == "Published custom pages have blank dynamic fields" {
        return text(language, TextKey::TeletextFieldHealthBrief).to_owned();
    }
    let Some(pages) = message
        .strip_prefix("Channel/page(s): ")
        .and_then(|rest| rest.strip_suffix(SUFFIX))
    else {
        return message.to_owned();
    };
    text(language, TextKey::TeletextFieldHealthHelp).replace("{pages}", pages)
}

fn teletext_configuration_health_message(
    language: UiLanguage,
    title: &str,
    message: &str,
) -> Option<String> {
    match title {
        "Teletext guide maintenance" => Some(teletext_guide_maintenance_message(language, message)),
        "Custom teletext fields" => Some(teletext_field_health_message(language, message)),
        "Teletext decoding" => Some(
            teletext_decoder_health_message(language, message)
                .unwrap_or(message)
                .to_owned(),
        ),
        "Teletext work configuration" => Some(
            teletext_work_health_message(language, message).unwrap_or_else(|| message.to_owned()),
        ),
        "Teletext output configuration" => Some(
            teletext_output_health_message(language, message)
                .unwrap_or(message)
                .to_owned(),
        ),
        "Teletext authoring configuration" => Some(
            teletext_authoring_health_message(language, message)
                .unwrap_or(message)
                .to_owned(),
        ),
        _ => None,
    }
}

fn jellyfin_stream_indexes_health_message(
    language: UiLanguage,
    title: &str,
    message: &str,
) -> Option<String> {
    if title != "Jellyfin stream indexes" {
        return None;
    }
    if message == "Jellyfin stream index repair needed" {
        return Some(text(language, TextKey::JellyfinStreamIndexesRepairBrief).to_owned());
    }
    let count = message.strip_suffix(" Jellyfin media versions need stream index repair. Rescan their libraries to repair audio, video and embedded subtitle routing. Saved track choices are retained. Disabled libraries remain disabled; enable scanning only if wanted.")?.parse::<usize>().ok()?;
    Some(
        text(language, TextKey::JellyfinStreamIndexesRepair).replace("{count}", &count.to_string()),
    )
}

fn local_date_added_health_message(
    language: UiLanguage,
    title: &str,
    message: &str,
) -> Option<String> {
    if title != "Search Projection" {
        return None;
    }
    if message == "Local date-added repair needed" {
        return Some(text(language, TextKey::LocalDateAddedRepairBrief).to_owned());
    }
    let count = message
        .strip_suffix(" local media items have an unset date added. Rescan their libraries to recover file creation dates; unavailable files remain unchanged. Recent-date searches can miss these items until repaired.")?
        .parse::<usize>().ok()?;
    Some(text(language, TextKey::LocalDateAddedRepair).replace("{count}", &count.to_string()))
}

const NEXT_ENCODER_KEYS: [TextKey; 5] = [
    TextKey::NextEncoderUnknown,
    TextKey::NextEncoderUnavailable,
    TextKey::NextEncoderSoftware,
    TextKey::NextEncoderFailed,
    TextKey::NextEncoderNvenc,
];

fn next_encoder_message(language: UiLanguage, message: &str) -> Option<String> {
    message
        .lines()
        .map(|line| {
            NEXT_ENCODER_KEYS.iter().find_map(|&key| {
                let detail = line.strip_prefix(text(UiLanguage::English, key))?;
                Some(format!("{}{detail}", text(language, key)))
            })
        })
        .collect::<Option<Vec<_>>>()
        .map(|lines| lines.join("\n"))
}

fn next_runtime_health_message(language: UiLanguage, title: &str, message: &str) -> Option<String> {
    if title != "Next Runtime Availability" || message.is_empty() {
        return None;
    }
    if let Some(localized) = next_encoder_message(language, message) {
        return Some(localized);
    }
    let versions = message
        .strip_prefix("Next configuration overlay needs a supported version URI (")?
        .strip_suffix("); review copy settings before upgrading an older overlay")?;
    // Retain the actual range in older persisted snapshots as well as the
    // selected plain/indexed runtime's current diagnostic.
    let range = match versions {
        "0.1.0 or 0.1.1" => "0.1.0–0.1.1",
        "0.1.0 through 0.1.4" => "0.1.0–0.1.4",
        "0.1.0 through 0.1.5" => "0.1.0–0.1.5",
        "0.1.0 through 0.1.6" => "0.1.0–0.1.6",
        _ => return None,
    };
    Some(text(language, TextKey::NextOverlaySchema).replace("{versions}", range))
}

pub fn health_check_message_text(
    language: UiLanguage,
    title: &str,
    message: &str,
    brief_message: &str,
) -> String {
    if let Some(localized) = playout_health_message(language, title, message) {
        return localized;
    }
    let displayed_message = if message.is_empty() {
        brief_message
    } else {
        message
    };
    if let Some(localized) =
        jellyfin_stream_indexes_health_message(language, title, displayed_message)
    {
        return localized;
    }
    if let Some(localized) = local_date_added_health_message(language, title, displayed_message) {
        return localized;
    }
    if let Some(localized) = next_runtime_health_message(language, title, displayed_message) {
        return localized;
    }
    if let Some(localized) =
        static_health_message(language, title, displayed_message, brief_message)
    {
        return localized.to_owned();
    }
    if matches!(title, "Scanner worker" | "Playback Data Access") {
        return scan_and_playback_health_message(language, title, displayed_message)
            .unwrap_or(displayed_message)
            .to_owned();
    }
    if let Some(localized) =
        teletext_configuration_health_message(language, title, displayed_message)
    {
        return localized;
    }

    if title == "Unavailable" {
        if let Some(localized) = unavailable_health_message(language, displayed_message) {
            return localized;
        }
    }
    if title == "JavaScript Audio Selection" {
        return javascript_audio_health_message(language, displayed_message, brief_message);
    }
    if title == ADDONS_HEALTH_TITLE {
        return tool_maintenance_health_message(language, displayed_message);
    }
    if title == "Add-on list disk usage" {
        if displayed_message == "Add-on list disk usage warning" {
            return text(language, TextKey::AddonListDiskUsageBrief).to_owned();
        }
        if let Some(lines) = displayed_message
            .lines()
            .map(|line| addon_list_disk_usage_line(language, line))
            .collect::<Option<Vec<_>>>()
        {
            return lines.join("\n");
        }
    }
    if let Some(localized) = addon_list_health_message(language, title, displayed_message) {
        return localized.to_owned();
    }
    if title == CLASSIC_PLAYOUT_STATE_TITLE {
        if let Some(playouts) = [
            (CLASSIC_PLAYOUT_STATE_MESSAGE_PREFIX, CLASSIC_PLAYOUT_STATE_MESSAGE_SUFFIX),
            ("Classic playout state is not safe to Refresh for: ", CLASSIC_PLAYOUT_STATE_LEGACY_SUFFIX),
            ("Classic playout state is not safe to Refresh or preserve the current programme for: ", CLASSIC_PLAYOUT_STATE_LEGACY_SUFFIX),
        ].into_iter().find_map(|(prefix, suffix)| displayed_message.strip_prefix(prefix)?.strip_suffix(suffix))
        {
            return languages_for(language).classic_playout_state_message(playouts);
        }
    }
    if title == SCAN_REFRESH_STATE_TITLE {
        if let Some((unresolved_resolutions, stale_resolutions, failed_intents, stale_intents)) =
            scan_refresh_state_counts(displayed_message)
        {
            return languages_for(language).scan_refresh_state_message(
                unresolved_resolutions,
                stale_resolutions,
                failed_intents,
                stale_intents,
            );
        }
    }
    if let Some(localized) = artwork_health_message(language, title, message, brief_message) {
        return localized;
    }
    if title == HLS_LIVE_DELIVERY_TITLE {
        if let Some((recent_under_runs, minutes, active_under_runs, fallbacks, fallback_hours)) =
            hls_live_delivery_counts(displayed_message)
        {
            return languages_for(language).hls_live_delivery_message(
                recent_under_runs,
                minutes,
                active_under_runs,
                fallbacks,
                fallback_hours,
            );
        }
    }
    displayed_message.to_owned()
}

fn artwork_health_message(
    language: UiLanguage,
    title: &str,
    message: &str,
    brief_message: &str,
) -> Option<String> {
    if title == ARTWORK_CARDINALITY_TITLE {
        let displayed = if message.is_empty() {
            brief_message
        } else {
            message
        };
        let counts = artwork_cardinality_counts(displayed)?;
        return Some(languages_for(language).artwork_cardinality_message(
            [
                counts.duplicate_show_rows,
                counts.duplicate_season_rows,
                counts.duplicate_episode_rows,
            ],
            [
                counts.published_items,
                counts.projection_rows,
                counts.distinct_episodes,
                counts.complete_hierarchy_rows,
                counts.hierarchy_episodes,
            ],
        ));
    }
    if title == "Subtitle Encoding" {
        let (count, unchecked) = brief_message.split_once(" subtitle encoding problem(s); ")?;
        let count = count.parse::<u64>().ok()?;
        let unchecked = unchecked
            .strip_suffix(" unchecked source(s)")?
            .parse::<u64>()
            .ok()?;
        let key = if message.is_empty() {
            TextKey::SubtitleEncodingBrief
        } else {
            TextKey::SubtitleEncodingMessage
        };
        return Some(
            text(language, key)
                .replace("{count}", &count.to_string())
                .replace("{unchecked}", &unchecked.to_string()),
        );
    }
    if title == "Subtitle Cleanup" {
        if brief_message == "Subtitle cache repair pending" {
            let key = if message.is_empty() {
                TextKey::SubtitleCacheRepairPendingBrief
            } else {
                TextKey::SubtitleCacheRepairPendingMessage
            };
            return Some(text(language, key).to_owned());
        }
        let count = brief_message
            .strip_suffix(" subtitle row(s) awaiting cleanup")?
            .parse::<u64>()
            .ok()?;
        let key = if message.is_empty() {
            TextKey::SubtitleCleanupBrief
        } else {
            TextKey::SubtitleCleanupMessage
        };
        return Some(text(language, key).replace("{count}", &count.to_string()));
    }
    if title != "Artwork Orphans" {
        return None;
    }
    let (actors, artwork) = brief_message.split_once(" orphan actor row(s) and ")?;
    let actors = actors.parse::<u64>().ok()?;
    let artwork = artwork
        .strip_suffix(" orphan artwork row(s)")?
        .parse::<u64>()
        .ok()?;
    let key = if message.is_empty() {
        TextKey::ArtworkOrphansBrief
    } else {
        TextKey::ArtworkOrphansMessage
    };
    Some(
        text(language, key)
            .replace("{actors}", &actors.to_string())
            .replace("{artwork}", &artwork.to_string()),
    )
}

fn hls_live_delivery_counts(message: &str) -> Option<(u64, u64, u64, u64, u64)> {
    let (recent_under_runs, message) = message.split_once(HLS_LIVE_DELIVERY_RECENT_SEPARATOR)?;
    let (minutes, message) = message.split_once(HLS_LIVE_DELIVERY_ACTIVE_SEPARATOR)?;
    let (active_under_runs, message) = message.split_once(HLS_LIVE_DELIVERY_FALLBACK_SEPARATOR)?;
    let (fallbacks, message) = message.split_once(HLS_LIVE_DELIVERY_FALLBACK_HOURS_SEPARATOR)?;
    let fallback_hours = message.strip_suffix(HLS_LIVE_DELIVERY_SUFFIX)?;
    Some((
        recent_under_runs.parse().ok()?,
        minutes.parse().ok()?,
        active_under_runs.parse().ok()?,
        fallbacks.parse().ok()?,
        fallback_hours.parse().ok()?,
    ))
}

fn scan_refresh_state_counts(message: &str) -> Option<(u64, u64, u64, u64)> {
    let message = message.strip_prefix(SCAN_REFRESH_STATE_MESSAGE_PREFIX)?;
    let (unresolved_resolutions, message) =
        message.split_once(SCAN_REFRESH_UNRESOLVED_RESOLUTION_SEPARATOR)?;
    let (stale_resolutions, message) =
        message.split_once(SCAN_REFRESH_STALE_RESOLUTION_SEPARATOR)?;
    let (failed_intents, message) = message.split_once(SCAN_REFRESH_FAILED_INTENT_SEPARATOR)?;
    let stale_intents = message.strip_suffix(SCAN_REFRESH_STALE_INTENT_SUFFIX)?;
    Some((
        unresolved_resolutions.parse().ok()?,
        stale_resolutions.parse().ok()?,
        failed_intents.parse().ok()?,
        stale_intents.parse().ok()?,
    ))
}

struct ArtworkCardinalityMessageCounts {
    duplicate_show_rows: i64,
    duplicate_season_rows: i64,
    duplicate_episode_rows: i64,
    published_items: i64,
    projection_rows: i64,
    distinct_episodes: i64,
    complete_hierarchy_rows: i64,
    hierarchy_episodes: i64,
}

fn artwork_cardinality_counts(message: &str) -> Option<ArtworkCardinalityMessageCounts> {
    let message = message.strip_prefix(ARTWORK_CARDINALITY_MESSAGE_PREFIX)?;
    let (duplicate_show_rows, message) = message.split_once(ARTWORK_CARDINALITY_SHOW_SEPARATOR)?;
    let (duplicate_season_rows, message) =
        message.split_once(ARTWORK_CARDINALITY_SEASON_SEPARATOR)?;
    let (duplicate_episode_rows, message) =
        message.split_once(ARTWORK_CARDINALITY_EPISODE_SEPARATOR)?;
    let (published_items, message) = message.split_once(ARTWORK_CARDINALITY_PUBLISHED_SEPARATOR)?;
    let (projection_rows, message) =
        message.split_once(ARTWORK_CARDINALITY_PROJECTION_SEPARATOR)?;
    let (distinct_episodes, message) =
        message.split_once(ARTWORK_CARDINALITY_DISTINCT_SEPARATOR)?;
    let (complete_hierarchy_rows, message) =
        message.split_once(ARTWORK_CARDINALITY_COMPLETE_SEPARATOR)?;
    let hierarchy_episodes = message.strip_suffix(ARTWORK_CARDINALITY_HIERARCHY_SUFFIX)?;
    Some(ArtworkCardinalityMessageCounts {
        duplicate_show_rows: duplicate_show_rows.parse().ok()?,
        duplicate_season_rows: duplicate_season_rows.parse().ok()?,
        duplicate_episode_rows: duplicate_episode_rows.parse().ok()?,
        published_items: published_items.parse().ok()?,
        projection_rows: projection_rows.parse().ok()?,
        distinct_episodes: distinct_episodes.parse().ok()?,
        complete_hierarchy_rows: complete_hierarchy_rows.parse().ok()?,
        hierarchy_episodes: hierarchy_episodes.parse().ok()?,
    })
}

pub fn unable_to_load_playback_troubleshooting(error: impl std::fmt::Display) -> String {
    languages_for(use_i18n()).unable_to_load_playback_troubleshooting(&error)
}

pub fn provide_i18n_context() {
    provide_context(load_language_initial());
}

pub fn use_i18n() -> UiLanguage {
    use_context::<UiLanguage>().unwrap_or_else(context_free_language)
}

/// The language used when no `UiLanguage` context is in scope.
///
/// Islands hydrate independently of the server shell, so an island that does
/// not call [`provide_i18n_context`] itself has no language context on the
/// client. Falling back to English there rendered every client-side label
/// (table rows, row actions, pagination, toasts) in English on a localized
/// page. The server-rendered `<html lang>` is the authoritative choice, so the
/// client reads it instead; the server always provides the context.
fn context_free_language() -> UiLanguage {
    #[cfg(all(not(feature = "ssr"), target_arch = "wasm32"))]
    {
        load_language_initial()
    }

    #[cfg(not(all(not(feature = "ssr"), target_arch = "wasm32")))]
    {
        UiLanguage::English
    }
}

pub fn tr(key: TextKey) -> &'static str {
    text(use_i18n(), key)
}

pub fn content_variant_badge_label(
    content_kind: ersatzrs_domain::ContentKind,
    sub_kind: Option<&str>,
) -> Option<String> {
    let prefix = match content_kind {
        ersatzrs_domain::ContentKind::Primary => return None,
        ersatzrs_domain::ContentKind::Extra => tr(TextKey::ContentVariantExtra),
        ersatzrs_domain::ContentKind::AlternateVersion => {
            tr(TextKey::ContentVariantAlternateVersion)
        }
    };
    let Some(sub_kind) = sub_kind
        .and_then(ersatzrs_domain::normalize_sub_kind_token)
        .filter(|value| !value.trim().is_empty())
    else {
        return Some(prefix.to_owned());
    };
    Some(format!(
        "{prefix}: {}",
        content_variant_sub_kind_label(&sub_kind)
    ))
}

pub fn content_variant_sub_kind_label(token: &str) -> String {
    let key = match token {
        "trailer" => Some(TextKey::ContentVariantTrailer),
        "behind_the_scenes" => Some(TextKey::ContentVariantBehindTheScenes),
        "deleted_scene" => Some(TextKey::ContentVariantDeletedScene),
        "featurette" => Some(TextKey::ContentVariantFeaturette),
        "interview" => Some(TextKey::ContentVariantInterview),
        "scene" => Some(TextKey::ContentVariantScene),
        "short" => Some(TextKey::ContentVariantShort),
        "other" => Some(TextKey::ContentVariantOther),
        "official_video" => Some(TextKey::ContentVariantOfficialVideo),
        "live" => Some(TextKey::ContentVariantLive),
        "unplugged" => Some(TextKey::ContentVariantUnplugged),
        "acoustic" => Some(TextKey::ContentVariantAcoustic),
        "remix" => Some(TextKey::ContentVariantRemix),
        "remaster" => Some(TextKey::ContentVariantRemaster),
        "extended" => Some(TextKey::ContentVariantExtended),
        "directors_cut" => Some(TextKey::ContentVariantDirectorsCut),
        _ => None,
    };
    key.map_or_else(|| token.replace('_', " "), |key| tr(key).to_owned())
}

pub fn text(language: UiLanguage, key: TextKey) -> &'static str {
    languages_for(language).text(key)
}

fn languages_for(language: UiLanguage) -> &'static dyn LanguageStrings {
    language_definition_for(language).strings
}

fn language_definition_for(language: UiLanguage) -> &'static LanguageDefinition {
    crate::admin::languages::LANGUAGES
        .iter()
        .find(|definition| definition.code == language.code())
        .unwrap_or(&crate::admin::languages::LANGUAGES[0])
}

pub trait LanguageStrings: Sync {
    fn text(&self, key: TextKey) -> &'static str;
    fn selected_count(&self, count: usize) -> String;
    fn item_count(&self, count: u64) -> String;
    fn element_group_count(&self, value: usize, one: TextKey, many: TextKey) -> String {
        let label = self.text(if value == 1 { one } else { many });
        format!("{value} {label}")
    }
    fn range_of(&self, start: u32, end: u32, total: u64) -> String;
    fn match_status(&self, matched: u64, total: u64) -> String;
    fn rows_per_page(&self, page_size: u32) -> String;
    fn page_of(&self, page: u32, total: u32) -> String;
    fn save_failed(&self, error: &dyn std::fmt::Display) -> String;
    fn delete_failed(&self, error: &dyn std::fmt::Display) -> String;
    fn empty_trash_failed(&self, error: &dyn std::fmt::Display) -> String;
    fn search_count(&self, total: u32, label: &'static str) -> String;
    fn selected_items_count(&self, count: usize) -> String;
    fn delete_selected_count(&self, count: usize) -> String;
    fn deleted_items_from_database(&self, count: u64) -> String;
    fn season_display_name(&self, number: i64) -> String;
    fn episode_display_subtitle(
        &self,
        show_title: Option<&str>,
        season_number: Option<i64>,
        episode_number: Option<i64>,
    ) -> Option<String>;
    fn media_item_fallback_label(&self, id: i64) -> String;
    fn schedule_item_fallback_label(&self, id: i64) -> String;
    fn schedule_error_message(&self, error: &str) -> String;
    fn scheduling_content_error_message(&self, error: &str) -> String;
    fn watermark_error_message(&self, error: &str) -> String;
    fn channel_streaming_mode_label(&self, mode: i32) -> String;
    fn channel_language_label(&self, code: &str) -> String;
    fn media_kind_label(&self, kind: i64) -> String;
    fn playout_schedule_kind_label(&self, kind: i32) -> String;
    fn library_kind_label(&self, kind: &str) -> String;
    fn ffmpeg_tonemap_algorithm_label(&self, algorithm: i32) -> String;
    fn ffmpeg_output_dynamic_range_label(&self, range: i32) -> String;
    fn ffmpeg_loudness_mode_label(&self, mode: i32) -> String;
    fn ffmpeg_profile_video_format_label(&self, format: i32, hardware_acceleration: i32) -> String;
    fn ffmpeg_profile_audio_format_label(&self, format: i32) -> String;
    fn ffmpeg_profile_error_message(&self, error: &str) -> String;
    fn settings_error_message(&self, error: &str) -> String;
    fn media_action_error_message(&self, error: &str) -> String;
    fn filler_error_message(&self, error: &str) -> String;
    fn media_browser_error_message(&self, error: &str) -> String;
    fn media_source_error_message(&self, error: &str) -> String;
    fn addon_media_list_error_message(&self, error: &str) -> String;
    fn addon_operation_error_message(&self, code: &str, detail: &str) -> String;
    fn upload_error_message(&self, error: &str) -> String;
    fn hardware_acceleration_option_label(&self, label: &str, supported: bool) -> String;
    fn emptied_trash_count(&self, count: u64) -> String;
    fn select_collection_to_add_selected_items(&self, count: usize) -> String;
    fn select_playlist_to_add_selected_items(&self, count: usize) -> String;
    fn added_items_to_collection(&self, count: u64) -> String;
    fn added_items_to_playlist(&self, count: usize) -> String;
    fn add_to_collection_failed(&self, error: &dyn std::fmt::Display) -> String;
    fn add_to_playlist_failed(&self, error: &dyn std::fmt::Display) -> String;
    fn no_media_source_configured(&self, provider: &'static str) -> String;
    fn provider_connection_title(&self, provider: &'static str) -> String;
    fn provider_libraries_title(&self, provider: &'static str) -> String;
    fn provider_path_replacements_title(&self, provider: &'static str) -> String;
    fn provider_path_label(&self, provider: &'static str) -> String;
    fn health_summary(&self, errors: u32, warnings: u32) -> String;
    fn classic_playout_state_message(&self, playouts: &str) -> String;
    fn scan_refresh_state_message(
        &self,
        unresolved_resolutions: u64,
        stale_resolutions: u64,
        failed_intents: u64,
        stale_intents: u64,
    ) -> String;
    fn artwork_cardinality_message(
        &self,
        duplicate_rows: [i64; 3],
        projection_counts: [i64; 5],
    ) -> String;
    fn hls_live_delivery_message(
        &self,
        recent_under_runs: u64,
        minutes: u64,
        active_under_runs: u64,
        fallbacks: u64,
        fallback_hours: u64,
    ) -> String;
    fn unable_to_load_playback_troubleshooting(&self, error: &dyn std::fmt::Display) -> String;
    fn playout_reset_prompt(&self, channel: &str, schedule: &str) -> String;
}

pub fn load_language_initial() -> UiLanguage {
    #[cfg(feature = "ssr")]
    {
        use crate::host::state::AppState;

        let Some(state) = use_context::<AppState>() else {
            tracing::warn!("admin language fallback: application state is unavailable");
            return UiLanguage::English;
        };
        load_language_initial_for_state(&state)
    }

    #[cfg(all(not(feature = "ssr"), target_arch = "wasm32"))]
    {
        web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
            .and_then(|element| element.get_attribute("lang"))
            .map_or(UiLanguage::English, |language| {
                UiLanguage::from_config(&language)
            })
    }

    #[cfg(all(not(feature = "ssr"), not(target_arch = "wasm32")))]
    {
        UiLanguage::English
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_language_initial_for_state(app_state: &crate::host::state::AppState) -> UiLanguage {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => match tokio::task::block_in_place(|| {
            handle.block_on(
                crate::admin::server_fns::settings::load_ui_language_for_api(
                    app_state.application.ports().admin_settings(),
                ),
            )
        }) {
            Ok(language) => language,
            Err(error) => {
                tracing::warn!(%error, "admin language fallback: persisted setting load failed");
                UiLanguage::English
            }
        },
        Err(error) => {
            tracing::warn!(%error, "admin language fallback: async runtime is unavailable");
            UiLanguage::English
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn supported_languages_follow_the_generated_registry() {
        let languages = crate::admin::languages::LANGUAGES;
        let options = supported_ui_language_options();

        assert_eq!(
            languages.first().map(|language| language.code),
            Some("en-us")
        );
        assert_eq!(options.len(), languages.len());

        let mut codes = HashSet::new();
        for (option, language) in options.iter().zip(languages) {
            assert!(
                codes.insert(language.code),
                "duplicate language code {}",
                language.code
            );
            assert!(!language.label.trim().is_empty());
            assert_eq!(option.value, language.code);
            assert_eq!(option.label, language.label);
            assert_eq!(normalize_ui_language(language.code), language.code);
            for alias in language.aliases {
                assert_eq!(normalize_ui_language(alias), language.code);
            }
        }
    }

    #[test]
    fn manifest_labels_prefer_the_selected_region_then_its_language() {
        let labels = std::collections::BTreeMap::from([
            ("en-US".to_owned(), "English".to_owned()),
            ("es".to_owned(), "General".to_owned()),
            ("es-ES".to_owned(), "Spain".to_owned()),
            ("nl-NL".to_owned(), "Nederlands".to_owned()),
        ]);
        assert_eq!(
            manifest_text(&labels, UiLanguage::from_config("es-es")),
            Some("Spain")
        );
        assert_eq!(
            manifest_text(&labels, UiLanguage::from_config("es-419")),
            Some("General")
        );
        assert_eq!(
            manifest_text(&labels, UiLanguage::Dutch),
            Some("Nederlands")
        );
        assert_eq!(manifest_text(&labels, UiLanguage::Polish), Some("English"));
    }

    #[test]
    fn remote_media_source_errors_follow_the_ui_culture() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for (error, key) in [
                (
                    "discover media server is unavailable: Check the server address, API key and library access.",
                    TextKey::MediaServerDiscoveryFailed,
                ),
                ("invalid address: is required", TextKey::AddressRequired),
                ("invalid api_key: is required", TextKey::ApiKeyRequired),
            ] {
                let wrapped = format!("error running server function: {error}");
                assert_eq!(media_source_error_text(language, &wrapped), text(language, key));
            }
        }
    }

    #[test]
    fn editor_errors_and_system_group_names_follow_the_ui_culture() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            assert_eq!(
                media_source_error_text(
                    language,
                    "error running server function: Local library 42 was not found"
                ),
                text(language, TextKey::LocalLibraryNotFound).replace("{id}", "42"),
            );
            assert_eq!(
                watermark_error_text(
                    language,
                    "error running server function: Watermark not found"
                ),
                watermark_error_text(language, "Watermark not found"),
            );
            assert_eq!(
                playlist_group_name(language, "Add-on Lists", true),
                text(language, TextKey::AddonMediaLists)
            );
            assert_eq!(
                playlist_group_name(language, "Add-on Lists", false),
                "Add-on Lists"
            );
        }
    }

    #[test]
    fn all_languages_translate_each_key() {
        let mut keys = HashSet::new();
        for key in ALL_TEXT_KEYS {
            assert!(keys.insert(*key), "duplicate text key: {key:?}");
        }

        for definition in crate::admin::languages::LANGUAGES {
            for key in ALL_TEXT_KEYS {
                assert!(
                    !definition.strings.text(*key).trim().is_empty(),
                    "{} has an empty translation for {key:?}",
                    definition.code
                );
            }
        }
    }

    #[test]
    fn delete_question_names_the_target_once_in_every_language() {
        for definition in crate::admin::languages::LANGUAGES {
            let question = definition.strings.text(TextKey::AreYouSureDelete);
            assert_eq!(question.matches("{name}").count(), 1, "{}", definition.code);
        }
    }

    #[test]
    fn numbered_episode_labels_use_conventional_notation_in_every_language() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for (season, episode, expected) in
                [(1, 1, "S01E01"), (0, 3, "S00E03"), (12, 123, "S12E123")]
            {
                assert_eq!(
                    episode_display_subtitle_text(language, None, Some(season), Some(episode))
                        .as_deref(),
                    Some(expected),
                    "{}",
                    definition.code
                );
                assert_eq!(
                    episode_display_subtitle_text(
                        language,
                        Some("Show"),
                        Some(season),
                        Some(episode)
                    ),
                    Some(format!("Show - {expected}")),
                    "{}",
                    definition.code
                );
            }
        }
    }

    #[test]
    fn unavailable_health_localizes_legacy_branding_without_rewriting_samples() {
        let legacy = "There are 2 items that are unavailable because ErsatzTV cannot find them on disk, including the following: /media/ErsatzTV.mkv";
        let current = "There are 2 items that are unavailable because ErsatzRS cannot find them on disk, including the following: /media/ErsatzTV.mkv";
        let remote = "There are 1 Remote Streams that are unavailable because their provider reports them as not playable, including the following: streams/fixture.yml";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let translated = health_check_message_text(language, "Unavailable", current, "");
            assert_eq!(
                translated,
                health_check_message_text(language, "Unavailable", legacy, "")
            );
            assert!(translated.contains("ErsatzRS"));
            assert!(translated.ends_with("/media/ErsatzTV.mkv"));
            assert!(!translated.contains("because ErsatzTV"));
            let provider = health_check_message_text(language, "Unavailable", remote, "");
            assert!(provider.ends_with("streams/fixture.yml"));
            assert!(!provider.contains("ErsatzRS"));
            assert_eq!(
                health_check_message_text(
                    language,
                    "Unavailable",
                    &format!("{legacy} {remote}"),
                    ""
                ),
                format!("{translated} {provider}")
            );
            let unknown = "ErsatzTV is part of an unrecognized provider diagnostic";
            assert_eq!(
                health_check_message_text(language, "Unavailable", unknown, ""),
                unknown
            );
        }
    }

    #[test]
    fn invalid_or_missing_episode_numbers_are_localized_as_unnumbered() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let unnumbered = definition.strings.text(TextKey::Unnumbered);

            assert_eq!(
                episode_display_subtitle_text(language, None, Some(0), Some(0)).as_deref(),
                Some(unnumbered),
                "{} rendered a zero-number sentinel",
                definition.code
            );
            assert_eq!(
                episode_display_subtitle_text(language, None, Some(-1), Some(3)).as_deref(),
                Some(unnumbered),
                "{} rendered an invalid season",
                definition.code
            );
            assert_eq!(
                episode_display_subtitle_text(language, None, Some(2), Some(0)).as_deref(),
                Some(unnumbered),
                "{} rendered a zero-episode sentinel",
                definition.code
            );
            assert_eq!(
                episode_display_subtitle_text(language, None, None, None).as_deref(),
                Some(unnumbered),
                "{} omitted the unnumbered identity",
                definition.code
            );
            assert!(
                episode_display_subtitle_text(language, Some("Show"), Some(2), None)
                    .is_some_and(|value| value.contains(unnumbered)),
                "{} rendered a partial episode number",
                definition.code
            );
            assert!(
                episode_display_subtitle_text(language, Some("Show"), Some(0), Some(3))
                    .is_some_and(|value| !value.contains(unnumbered)),
                "{} hid a valid season-zero special",
                definition.code
            );
        }
    }

    #[test]
    fn composer_validation_errors_are_localized_for_every_language() {
        let errors = [
            ("search_query.required", TextKey::SearchQueryRequired),
            (
                "invalid query: every search rule needs a field and value",
                TextKey::SearchRuleValueRequired,
            ),
            (
                "error running server function: search_query.group_required",
                TextKey::SearchGroupRequired,
            ),
            (
                "invalid name: Saved search name must be unique",
                TextKey::SavedSearchNameUnique,
            ),
        ];

        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for (error, key) in errors {
                assert_eq!(
                    search_query_error_text(language, error),
                    definition.strings.text(key),
                    "{} did not localize {error}",
                    definition.code
                );
            }
        }
    }

    #[test]
    fn addon_check_points_only_to_the_declared_unavailable_executable_in_every_language() {
        let detail = "configured executable TOOL_BIN is unavailable; check the executable setting";
        let diagnostic = AddonOperationError::new("missing-setting", detail);
        let error = format!("error running server function: {diagnostic}");
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let keys = ["TOOL_BIN".to_owned()];
            let (message, field) = addon_check_error_text(language, &error, &keys);
            assert_eq!(field.as_deref(), Some("TOOL_BIN"));
            assert!(message.contains("TOOL_BIN"));
            assert!(message.contains(text(language, TextKey::AddonToolUnavailableHelp)));
            assert!(!message.contains(ADDON_OPERATION_ERROR_MARKER));
            assert_eq!(addon_check_error_text(language, &error, &[]).1, None);
            for other in [
                AddonOperationError::new("missing-secret", detail).to_string(),
                AddonOperationError::new("missing-setting", format!("{detail} PRIVATE"))
                    .to_string(),
                format!("{ADDON_OPERATION_ERROR_MARKER}PRIVATE"),
            ] {
                let (message, field) = addon_check_error_text(language, &other, &keys);
                assert!(field.is_none());
                assert!(!message.contains("PRIVATE"));
                assert!(!message.contains(ADDON_OPERATION_ERROR_MARKER));
            }
        }
    }

    #[test]
    fn addon_operation_codes_are_localized_for_every_language() {
        let codes = [
            "missing-setting",
            "missing-secret",
            "provider-unreachable",
            "provider-rejected",
            "provider-rate-limited",
            "not-found",
            "unsupported-url",
            "future-provider-code",
        ];
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for code in codes {
                let diagnostic = AddonOperationError::new(code, "safe detail");
                let error = format!("repository failure: {diagnostic}");
                let localized = addon_media_list_error_text(language, &error);
                assert!(
                    localized.contains("safe detail"),
                    "{}: {code}",
                    definition.code
                );
                assert!(!localized.contains(ADDON_OPERATION_ERROR_MARKER));
                assert!(!localized.starts_with(code));
            }
        }
    }

    #[test]
    fn scripted_teletext_readiness_health_is_localized_in_every_culture() {
        let message = "Scripted teletext interval for channel 17: active override is unavailable; the published timeline is retained.\nScripted teletext interval for channel 23: scoped native generation is not available; the published timeline is retained.\nFuture diagnostic retained.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let localized = health_check_message_text(
                language,
                "Scripted Playout State",
                message,
                "2 state error(s)",
            );
            let lines = localized.lines().collect::<Vec<_>>();
            assert_eq!(lines.len(), 3, "{}", definition.code);
            assert!(lines[0].contains("17"));
            assert!(lines[1].contains("23"));
            assert_eq!(lines[2], "Future diagnostic retained.");
            assert!(!localized.contains("{channel}"));
            assert!(!localized.contains("active override is unavailable;"));
            assert!(!localized.contains("scoped native generation is not available;"));
            for key in [
                TextKey::ScriptedTeletextOverrideUnavailable,
                TextKey::ScriptedTeletextGenerationUnavailable,
            ] {
                assert_eq!(text(language, key).matches("{channel}").count(), 1);
            }
            if language != UiLanguage::English {
                assert_ne!(
                    localized,
                    health_check_message_text(
                        UiLanguage::English,
                        "Scripted Playout State",
                        message,
                        ""
                    )
                );
            }
        }
        assert_eq!(health_check_message_text(UiLanguage::English, "Scripted Playout State", message, ""),
            "Channel 17: the active teletext selection is unavailable. The published schedule is retained.\nChannel 23: pages for the active teletext profile are not ready. The published schedule is retained.\nFuture diagnostic retained.");
    }

    #[test]
    fn scripted_teletext_readiness_keeps_unknown_framing_and_timeline_rejection_details() {
        let clause = "active override is unavailable; the published timeline is retained.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for channel in [
                "0",
                "-1",
                "+17",
                "017",
                "x",
                "9223372036854775808",
                "123456789012345678901234567890",
            ] {
                let malformed =
                    format!("Scripted teletext interval for channel {channel}: {clause}");
                assert_eq!(
                    health_check_message_text(language, "Scripted Playout State", &malformed, ""),
                    malformed
                );
            }
            let unknown = "Scripted teletext interval for channel 17: future diagnostic; the published timeline is retained.";
            assert_eq!(
                health_check_message_text(language, "Scripted Playout State", unknown, ""),
                unknown
            );
            let recognized = format!("Scripted teletext interval for channel 17: {clause}");
            assert_eq!(
                health_check_message_text(language, "Other health title", &recognized, ""),
                recognized
            );
            let combined = format!(
                "{recognized}\nScripted timeline rejected: synthetic incompatible checkpoint"
            );
            let localized =
                health_check_message_text(language, "Scripted Playout State", &combined, "");
            assert!(localized.starts_with(text(language, TextKey::ScriptedTimelineRejected)));
            assert!(localized.contains("17"));
            assert!(localized
                .ends_with("Scripted timeline rejected: synthetic incompatible checkpoint"));
            assert!(!localized.contains(clause));
        }
    }

    #[test]
    fn empty_block_health_guidance_does_not_recommend_a_reset() {
        let message = "50 - Example (playout 88): no scheduled Block items. Check templates, calendar and source collections, then rebuild the playout.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let translated =
                health_check_message_text(language, "Block Playout State", message, "");
            assert!(translated.starts_with("50 - Example (playout 88)"));
            assert!(translated.contains(text(language, TextKey::BlockPlayoutEmpty)));
            assert!(!translated.contains(text(language, TextKey::PlayoutContinuityUnavailable)));
        }
    }

    #[test]
    fn programme_checkpoint_health_text_is_localized_for_every_language() {
        for engine in ["YAML", "Block"] {
            let title = format!("{engine} Playout State");
            let message = format!(
                "50 - Health (playout 88): missing or incompatible {engine} boundary checkpoint; Refresh is unsafe. Use an explicit Reset to create compatible state."
            );
            for definition in crate::admin::languages::LANGUAGES {
                let language = UiLanguage::from_config(definition.code);
                let localized_title = health_check_title_text(language, &title);
                let localized =
                    health_check_message_text(language, &title, &message, "1 state error(s)");
                assert!(localized.contains("50 - Health (playout 88)"));
                assert!(localized.contains(text(language, TextKey::PlayoutContinuityUnavailable)));
                if definition.code != UiLanguage::English.code() {
                    assert_ne!(localized_title, title);
                    assert_ne!(localized, message);
                }
            }
        }
    }

    #[test]
    fn external_json_health_guidance_uses_translated_actions_in_every_culture() {
        let reasons = [
            "Direct file updates; no accepted planning baseline.",
            "The source path differs from the accepted planning.",
            "The accepted planning has no future programmes.",
            "The accepted planning is invalid or unsupported.",
            "Next does not consume external planning.",
        ];
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for reason in reasons {
                let message = format!("50 - External: {reason}");
                let localized = health_check_message_text(
                    language,
                    "External JSON Playout State",
                    &message,
                    "",
                );
                assert!(localized.starts_with("50 - External: "));
                assert_ne!(localized, message);
                assert!(!localized.contains('{'));
            }
            let help = external_json_help_text(language, TextKey::ExternalJsonDirectHelp);
            assert!(help.contains(text(language, TextKey::RefreshPlayout)));
            assert!(help.contains(text(language, TextKey::ResetPlayout)));
            let accepted = external_json_help_text(language, TextKey::ExternalJsonAcceptedHelp);
            assert!(accepted.contains(text(language, TextKey::ContinuePlayout)));
            assert!(!accepted.contains('{'));
        }
    }

    #[test]
    fn classic_playout_health_text_is_localized_for_every_language() {
        for message in [
            format!(
                "{CLASSIC_PLAYOUT_STATE_MESSAGE_PREFIX}50 - Health{CLASSIC_PLAYOUT_STATE_MESSAGE_SUFFIX}"
            ),
            format!(
                "Classic playout state is not safe to Refresh for: 50 - Health{CLASSIC_PLAYOUT_STATE_LEGACY_SUFFIX}"
            ),
            format!(
                "Classic playout state is not safe to Refresh or preserve the current programme for: 50 - Health{CLASSIC_PLAYOUT_STATE_LEGACY_SUFFIX}"
            ),
        ] {
            for definition in crate::admin::languages::LANGUAGES {
                let language = UiLanguage::from_config(definition.code);
                let title = health_check_title_text(language, CLASSIC_PLAYOUT_STATE_TITLE);
                let localized = health_check_message_text(
                    language,
                    CLASSIC_PLAYOUT_STATE_TITLE,
                    &message,
                    "1 Classic playout state error(s)",
                );
                assert!(!title.trim().is_empty());
                assert!(localized.contains("50 - Health"));
                if definition.code != UiLanguage::English.code() {
                    assert_ne!(title, CLASSIC_PLAYOUT_STATE_TITLE);
                    assert!(!localized.starts_with("Classic playout state"));
                }
            }
        }
    }

    #[test]
    fn automatic_publication_hold_health_is_localized_for_every_language() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let localized = health_check_message_text(
                language,
                "Add-on media lists",
                "Automatic publication needs review",
                "Automatic publication needs review",
            );
            assert_eq!(localized, text(language, TextKey::AutoPublicationHeld));
            if definition.code != UiLanguage::English.code() {
                assert_ne!(localized, "Automatic publication needs review");
            }
        }
    }

    #[test]
    fn structured_tool_warning_names_program_and_versions_in_every_language() {
        let details = ersatzrs_addon_contract::AddonToolUpdateWarning {
            program: "Example Player".to_owned(),
            installed_version: "1.0".to_owned(),
            latest_version: "1.2".to_owned(),
        };
        let code = Some("tool-update-failed-stale");
        let raw = "SYNTHETIC_PRIVATE_PROVIDER_PROSE";
        let health = format!(
            "org.example.fixture last reported warning readiness (tool-update-failed-stale): {}",
            serde_json::to_string(&details).unwrap()
        );
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let localized = addon_check_message_text(language, code, raw, Some(&details));
            for value in ["Example Player", "1.0", "1.2"] {
                assert!(localized.contains(value));
            }
            assert!(!localized.contains('{'));
            assert!(!localized.contains(raw));
            assert_eq!(
                health_check_message_text(language, "Add-ons", &health, ""),
                format!("org.example.fixture: {localized}")
            );
            let invalid = ersatzrs_addon_contract::AddonToolUpdateWarning {
                program: "SYNTHETIC_PRIVATE/path".to_owned(),
                ..details.clone()
            };
            assert_eq!(
                addon_check_message_text(language, code, raw, Some(&invalid)),
                text(language, TextKey::AddonToolUpdateFailedStale)
            );
            assert_eq!(
                addon_check_message_text(language, Some("ready"), "Ready", Some(&details)),
                "Ready"
            );
        }
    }

    #[test]
    fn failed_stale_readiness_is_localized_without_changing_other_findings() {
        let warning =
            "org.example.fixture last reported warning readiness (tool-update-failed-stale)";
        let other = "org.example.other last reported unavailable readiness (missing-command)";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let expected = text(language, TextKey::AddonToolUpdateFailedStale);
            assert_eq!(
                health_check_message_text(language, "Add-ons", warning, ""),
                format!("org.example.fixture: {expected}")
            );
            let combined = format!(
                "Tool maintenance org.example.fixture/YT_DLP_BIN: update_failed; {warning}; {other}"
            );
            let localized = health_check_message_text(language, "Add-ons", &combined, "");
            assert!(localized.contains(expected));
            assert!(localized.contains(text(language, TextKey::AddonToolFailedHelp)));
            assert!(localized.ends_with(other));
            assert!(!localized.contains("tool-update-failed-stale"));
            assert_eq!(
                health_check_message_text(language, "Add-ons", other, ""),
                other
            );
            if language != UiLanguage::English {
                assert_ne!(
                    expected,
                    text(UiLanguage::English, TextKey::AddonToolUpdateFailedStale)
                );
            }
        }
    }

    #[test]
    fn tool_maintenance_health_remediation_is_localized_without_raw_diagnostics() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for code in [
                "unsupported_installation",
                "update_failed",
                "version_probe_failed",
                "tool_unavailable",
                "tool-busy",
                "tool-cleanup-required",
                "SYNTHETIC_PRIVATE_DIAGNOSTIC",
            ] {
                let message = format!("Tool maintenance org.example.fixture/YT_DLP_BIN: {code}");
                let localized = health_check_message_text(language, "Add-ons", &message, "");
                assert!(localized.contains("org.example.fixture/YT_DLP_BIN"));
                assert!(!localized.contains(code));
                assert!(localized.contains(text(
                    language,
                    addon_tool_maintenance_diagnostic(Some(code)).unwrap()
                )));
                if code == "tool-cleanup-required" {
                    assert!(localized.contains(ADDON_TOOL_OFFLINE_RECOVERY_COMMAND));
                    assert!(localized.contains("--state-dir"));
                    assert!(localized.contains("ersatzrs-web.exe"));
                    if language != UiLanguage::English {
                        assert_ne!(
                            text(language, TextKey::AddonToolCleanupHelp),
                            text(UiLanguage::English, TextKey::AddonToolCleanupHelp)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn scan_worker_health_is_localized_for_every_language() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            assert_eq!(
                health_check_title_text(language, "Scanner worker"),
                text(language, TextKey::ScanWorkerTitle)
            );
            for key in [
                TextKey::ScanWorkerUnavailableBrief,
                TextKey::ScanWorkerUnavailableHelp,
            ] {
                let canonical = text(UiLanguage::English, key);
                let localized = text(language, key);
                assert_eq!(
                    health_check_message_text(language, "Scanner worker", canonical, canonical),
                    localized
                );
                assert_eq!(
                    health_check_message_text(language, "Scanner worker", "", canonical),
                    localized
                );
                if language != UiLanguage::English {
                    assert_ne!(localized, canonical);
                }
            }
            assert_eq!(
                health_check_message_text(
                    language,
                    "Scanner worker",
                    "Unknown future diagnostic",
                    ""
                ),
                "Unknown future diagnostic"
            );
        }
    }

    #[test]
    fn legacy_wrapper_capacity_health_is_localized_for_every_language() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            assert_eq!(
                health_check_title_text(language, "Playback Data Access"),
                text(language, TextKey::PlaybackDataAccessTitle)
            );
            for key in [
                TextKey::LegacyMpegTsCapacityBrief,
                TextKey::LegacyMpegTsCapacityHelp,
            ] {
                let canonical = text(UiLanguage::English, key);
                let localized = text(language, key);
                assert_eq!(
                    health_check_message_text(
                        language,
                        "Playback Data Access",
                        canonical,
                        canonical
                    ),
                    localized
                );
                assert_eq!(
                    health_check_message_text(language, "Playback Data Access", "", canonical),
                    localized
                );
                if language != UiLanguage::English {
                    assert_ne!(localized, canonical);
                }
            }
            assert_eq!(
                health_check_message_text(
                    language,
                    "Playback Data Access",
                    "unrecognized diagnostic",
                    ""
                ),
                "unrecognized diagnostic"
            );
        }
    }

    #[test]
    fn current_and_retained_source_storage_health_messages_use_every_locale() {
        // Use the actual backend literals: generating the input from the UI's
        // English catalog cannot detect a backend/catalog contract mismatch.
        let messages = [
            "Source storage configuration is invalid or unavailable. Optional local and provider teletext captions are unavailable; ordinary audio/video playback remains available.",
            "Provider source storage configuration is invalid or unavailable. Optional provider teletext captions are unavailable; ordinary audio/video playback remains available.",
        ];
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let expected = text(language, TextKey::TeletextSourceStorageInvalid);
            for message in messages {
                assert_eq!(
                    health_check_message_text(
                        language,
                        "Teletext work configuration",
                        message,
                        message
                    ),
                    expected,
                    "{} must recognize the backend or retained warning",
                    definition.code,
                );
                assert_eq!(
                    health_check_message_text(language, "Teletext work configuration", "", message),
                    expected,
                );
            }
            if language != UiLanguage::English {
                assert_ne!(expected, messages[0]);
            }
        }
    }

    #[test]
    fn teletext_work_configuration_health_is_localized_for_every_language() {
        let title = "Teletext work configuration";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            assert_eq!(
                health_check_title_text(language, title),
                text(language, TextKey::TeletextWorkTitle)
            );
            for key in [
                TextKey::TeletextWorkDefault,
                TextKey::TeletextWorkInvalid,
                TextKey::TeletextSourceStorageInvalid,
            ] {
                let canonical = text(UiLanguage::English, key);
                let localized = text(language, key);
                assert!(!localized.is_empty());
                assert_eq!(
                    health_check_message_text(language, title, canonical, canonical),
                    localized
                );
                assert_eq!(
                    health_check_message_text(language, title, "", canonical),
                    localized
                );
                if language != UiLanguage::English {
                    assert_ne!(localized, canonical);
                }
            }
            // u64 parsing also localizes native 64-bit settings in WASM32 admin.
            for count in [1_u64, 3, 4_294_967_296] {
                let canonical = text(UiLanguage::English, TextKey::TeletextWorkConfigured)
                    .replace("{count}", &count.to_string());
                let localized = text(language, TextKey::TeletextWorkConfigured)
                    .replace("{count}", &count.to_string());
                assert_eq!(
                    health_check_message_text(language, title, &canonical, &canonical),
                    localized
                );
                assert_eq!(
                    health_check_message_text(language, title, "", &canonical),
                    localized
                );
                assert!(localized.contains(&count.to_string()));
                if language != UiLanguage::English {
                    assert_ne!(localized, canonical);
                }
            }
        }
        let unknown = "The configured limit is 0 concurrent native teletext operations. This is not a memory limit or proof that authored pages are ready.";
        assert_eq!(
            health_check_message_text(UiLanguage::Dutch, title, unknown, unknown),
            unknown
        );
    }

    #[test]
    fn teletext_profile_controls_localize_static_outcomes_without_payload_echo() {
        let errors = [
            ("conflict", TextKey::TeletextAdminConflict),
            ("invalid", TextKey::TeletextAdminInvalid),
            ("unavailable", TextKey::TeletextAdminUnavailable),
            ("wrong-addon", TextKey::TeletextAdminWrongAddon),
            ("missing-profile", TextKey::ProfileNotFound),
            ("deleted-profile", TextKey::TeletextProfileDeleted),
            ("limit", TextKey::TeletextAdminLimit),
            ("storage", TextKey::TeletextAdminUnavailable),
        ];
        let availability = [
            ("configured", TextKey::TeletextProfileConfigured),
            (
                "missing-installation",
                TextKey::TeletextProfileMissingInstallation,
            ),
            (
                "disabled-installation",
                TextKey::TeletextProfileDisabledInstallation,
            ),
            (
                "incompatible-installation",
                TextKey::TeletextProfileIncompatibleInstallation,
            ),
            ("invalid-settings", TextKey::TeletextProfileInvalidSettings),
            ("deleted-profile", TextKey::TeletextProfileDeleted),
            (
                "stale-installation",
                TextKey::TeletextProfileStaleInstallation,
            ),
        ];
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for (code, key) in errors {
                assert_eq!(
                    teletext_admin_error_text(language, code),
                    text(language, key)
                );
            }
            for (code, key) in availability {
                assert_eq!(
                    teletext_profile_availability_text(language, code),
                    text(language, key)
                );
            }
            for key in [
                TextKey::TeletextChannelTitle,
                TextKey::TeletextChannelBaseHelp,
                TextKey::TeletextProfileInheritHelp,
                TextKey::TeletextProfileRepairHelp,
            ] {
                assert!(!text(language, key).is_empty());
                if language != UiLanguage::English {
                    assert_ne!(text(language, key), text(UiLanguage::English, key));
                }
            }
            assert_eq!(
                teletext_admin_error_text(language, "synthetic-private-error-payload"),
                text(language, TextKey::TeletextAdminInvalid),
            );
            assert_eq!(
                teletext_profile_availability_text(language, "synthetic-private-state"),
                text(language, TextKey::TeletextAdminUnavailable),
            );
        }
    }

    #[test]
    fn teletext_decoder_health_is_localized_for_every_language() {
        let outcomes = [
            TextKey::TeletextDecoderReady,
            TextKey::TeletextDecoderMissing,
            TextKey::TeletextDecoderOptions,
            TextKey::TeletextDecoderHelpFailed,
            TextKey::TeletextDecoderTextFailed,
            TextKey::TeletextDecoderBitmapFailed,
            TextKey::TeletextDecoderOriginalPtsUnavailable,
            TextKey::TeletextCarriageReady,
            TextKey::TeletextCarriageMissing,
            TextKey::TeletextCarriageInvalid,
            TextKey::TeletextCarriageOutput,
        ];
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            assert_eq!(
                health_check_title_text(language, "Teletext decoding"),
                text(language, TextKey::TeletextDecoderTitle)
            );
            for key in outcomes {
                let canonical = text(UiLanguage::English, key);
                let localized = text(language, key);
                assert!(!localized.is_empty());
                assert_eq!(
                    health_check_message_text(language, "Teletext decoding", canonical, canonical),
                    localized
                );
                assert_eq!(
                    health_check_message_text(language, "Teletext decoding", "", canonical),
                    localized
                );
                if language != UiLanguage::English {
                    assert_ne!(localized, canonical);
                }
            }
        }
    }

    #[test]
    fn teletext_output_health_is_localized_for_every_language_without_runtime_acceptance_claims() {
        let title = "Teletext output configuration";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            assert_eq!(
                health_check_title_text(language, title),
                text(language, TextKey::TeletextOutputTitle)
            );
            for key in [
                TextKey::TeletextOutputAbsentBrief,
                TextKey::TeletextOutputAbsentHelp,
                TextKey::TeletextOutputConfiguredBrief,
                TextKey::TeletextOutputConfiguredHelp,
                TextKey::TeletextOutputInvalidBrief,
                TextKey::TeletextOutputInvalidHelp,
                TextKey::TeletextOutputUnreadableBrief,
                TextKey::TeletextOutputUnreadableHelp,
            ] {
                let canonical = text(UiLanguage::English, key);
                let localized = text(language, key);
                assert!(!localized.is_empty());
                assert_eq!(
                    health_check_message_text(language, title, canonical, canonical),
                    localized
                );
                assert_eq!(
                    health_check_message_text(language, title, "", canonical),
                    localized
                );
                if language != UiLanguage::English {
                    assert_ne!(localized, canonical);
                }
            }
        }
    }

    #[test]
    fn next_encoder_health_is_localized_for_every_language() {
        let english = UiLanguage::English;
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for key in NEXT_ENCODER_KEYS {
                let raw = format!("{} (12.3, cuda, hevc, 10 bit)", text(english, key));
                assert_eq!(
                    health_check_message_text(language, "Next Runtime Availability", &raw, ""),
                    format!("{} (12.3, cuda, hevc, 10 bit)", text(language, key))
                );
            }
        }
    }

    #[test]
    fn channel_programming_health_is_localized_for_every_language() {
        let title = "Channel programming";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            assert_eq!(
                health_check_title_text(language, title),
                text(language, TextKey::ChannelProgramming)
            );
            for key in [
                TextKey::ChannelProgrammingPending,
                TextKey::ChannelProgrammingFeed,
                TextKey::ChannelProgrammingUnresolved,
                TextKey::ChannelProgrammingPublication,
            ] {
                let english = text(UiLanguage::English, key);
                for message in [english, ""] {
                    assert_eq!(
                        health_check_message_text(language, title, message, english),
                        text(language, key)
                    );
                }
            }
        }
    }

    #[test]
    fn channel_package_health_is_localized_for_every_language() {
        let title = "Channel Packages";
        let message = "A channel package logo or graphic is missing. Check the linked channel artwork and graphics.";
        let brief = "Missing channel package artwork";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            assert_eq!(
                health_check_title_text(language, title),
                text(language, TextKey::ChannelPackageHealth)
            );
            assert_eq!(
                health_check_message_text(language, title, message, brief),
                text(language, TextKey::ChannelPackageArtworkMissing)
            );
            assert_eq!(
                health_check_message_text(language, title, "", brief),
                text(language, TextKey::ChannelPackageArtworkMissingBrief)
            );
        }
    }

    #[test]
    fn next_overlay_health_is_localized_for_every_language() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let title = "Next Runtime Availability";
            assert_eq!(
                health_check_title_text(language, title),
                text(language, TextKey::NextRuntimeAvailability)
            );
            for (message, key) in [
                (
                    "Next runtime session controls could not be verified; enabled Next channels require a qualified runtime with idle timeout and startup buffering support",
                    TextKey::NextSessionContract,
                ),
                (
                    "Next runtime session controls are unavailable",
                    TextKey::NextSessionContractBrief,
                ),
                (
                    "Next configuration overlay is unavailable or invalid",
                    TextKey::NextOverlayInvalid,
                ),
                (
                    "Next configuration overlay needs a supported version URI (0.1.0 or 0.1.1); review copy settings before upgrading an older overlay",
                    TextKey::NextOverlaySchema,
                ),
                (
                    "Next configuration overlay validation is incomplete",
                    TextKey::NextOverlayIncomplete,
                ),
            ] {
                let expected = text(language, key).replace("{versions}", "0.1.0–0.1.1");
                assert_eq!(
                    health_check_message_text(language, title, message, message),
                    expected
                );
                assert_eq!(
                    health_check_message_text(language, title, "", message),
                    expected
                );
            }
            for key in [
                TextKey::NextRuntimeAvailability,
                TextKey::NextOverlayInvalid,
                TextKey::NextOverlaySchema,
                TextKey::NextOverlayIncomplete,
                TextKey::NextSessionContract,
                TextKey::NextSessionContractBrief,
            ] {
                assert!(!text(language, key).is_empty());
                if language != UiLanguage::English {
                    assert_ne!(text(language, key), text(UiLanguage::English, key));
                }
            }
        }
    }

    #[test]
    fn next_overlay_schema_ranges_keep_current_and_historical_diagnostics_localized() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for (wire_range, display_range) in [
                ("0.1.0 or 0.1.1", "0.1.0–0.1.1"),
                ("0.1.0 through 0.1.4", "0.1.0–0.1.4"),
                ("0.1.0 through 0.1.5", "0.1.0–0.1.5"),
                ("0.1.0 through 0.1.6", "0.1.0–0.1.6"),
            ] {
                let message = format!("Next configuration overlay needs a supported version URI ({wire_range}); review copy settings before upgrading an older overlay");
                let expected =
                    text(language, TextKey::NextOverlaySchema).replace("{versions}", display_range);
                for (full, brief) in [(&*message, ""), ("", &*message)] {
                    let localized = health_check_message_text(
                        language,
                        "Next Runtime Availability",
                        full,
                        brief,
                    );
                    assert_eq!(localized, expected);
                    assert!(!localized.contains('{'));
                    if language != UiLanguage::English {
                        assert_ne!(localized, message);
                    }
                }
            }
            let future = "Next configuration overlay needs a supported version URI (0.1.0 through 0.1.99); review copy settings before upgrading an older overlay";
            assert_eq!(
                health_check_message_text(language, "Next Runtime Availability", future, ""),
                future
            );
        }
    }

    #[test]
    fn javascript_audio_health_is_localized_for_every_language() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let title = health_check_title_text(language, "JavaScript Audio Selection");
            assert_eq!(
                title,
                text(language, TextKey::JavascriptAudioSelectionTitle)
            );
            let healthy = health_check_message_text(
                language,
                "JavaScript Audio Selection",
                "No failures",
                "No selector failures recorded",
            );
            assert_eq!(
                healthy,
                text(language, TextKey::JavascriptAudioSelectionHealthy)
            );
            let warning = health_check_message_text(
                language,
                "JavaScript Audio Selection",
                "12 JavaScript audio-selector loading or execution failures recorded since startup.",
                "JavaScript audio selection fell back",
            );
            assert!(warning.contains("12"));
            assert!(!warning.contains("{count}"));
            if language != UiLanguage::English {
                assert_ne!(
                    healthy,
                    text(
                        UiLanguage::English,
                        TextKey::JavascriptAudioSelectionHealthy
                    )
                );
            }
        }
    }

    #[test]
    fn playback_time_validation_is_localized_for_every_language() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for key in [
                TextKey::PreviewStartHelp,
                TextKey::PreviewStartRequired,
                TextKey::PreviewStartInvalid,
            ] {
                let localized = text(language, key);
                assert!(!localized.trim().is_empty(), "{}", definition.code);
                if language != UiLanguage::English {
                    assert_ne!(
                        localized,
                        text(UiLanguage::English, key),
                        "{}",
                        definition.code
                    );
                }
            }
            assert!(text(language, TextKey::PreviewStartHelp).contains("UTC"));
        }
    }

    #[test]
    fn row295_jellyfin_index_health_is_localized_for_every_language() {
        let message = "17 Jellyfin media versions need stream index repair. Rescan their libraries to repair audio, video and embedded subtitle routing. Saved track choices are retained. Disabled libraries remain disabled; enable scanning only if wanted.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let title = "Jellyfin stream indexes";
            assert_eq!(
                health_check_title_text(language, title),
                text(language, TextKey::JellyfinStreamIndexesTitle)
            );
            let localized = health_check_message_text(language, title, message, "");
            assert_eq!(
                localized,
                text(language, TextKey::JellyfinStreamIndexesRepair).replace("{count}", "17")
            );
            assert!(!localized.contains('{'));
            assert_eq!(
                health_check_message_text(
                    language,
                    title,
                    "",
                    "Jellyfin stream index repair needed"
                ),
                text(language, TextKey::JellyfinStreamIndexesRepairBrief)
            );
            if language != UiLanguage::English {
                assert_ne!(localized, message);
                assert_ne!(health_check_title_text(language, title), title);
            }
            assert_eq!(
                health_check_message_text(language, title, "future diagnostic", ""),
                "future diagnostic"
            );
            assert_eq!(
                health_check_message_text(language, "Other check", message, ""),
                message
            );
        }
    }

    #[test]
    fn row290_date_added_health_is_localized_for_every_language() {
        let message = "17 local media items have an unset date added. Rescan their libraries to recover file creation dates; unavailable files remain unchanged. Recent-date searches can miss these items until repaired.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let localized = health_check_message_text(language, "Search Projection", message, "");
            assert_eq!(
                localized,
                text(language, TextKey::LocalDateAddedRepair).replace("{count}", "17")
            );
            assert!(!localized.contains('{'));
            assert_eq!(
                health_check_message_text(
                    language,
                    "Search Projection",
                    "",
                    "Local date-added repair needed"
                ),
                text(language, TextKey::LocalDateAddedRepairBrief)
            );
            if language != UiLanguage::English {
                assert_ne!(localized, message);
            }
            assert_eq!(
                health_check_message_text(language, "Search Projection", "future diagnostic", ""),
                "future diagnostic"
            );
        }
    }

    #[test]
    fn addon_list_disk_usage_health_is_localized_for_every_language() {
        let title = "Add-on list disk usage";
        let message = "List #1: 25.000 GB used; warning at 25 GB.\nCombined: 250.000 GB used; warning at 250 GB.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for (diagnostic, key) in [
                (
                    "Add-on list disk usage could not be measured completely. Check storage access and retry the health check.",
                    TextKey::AddonListDiskUsageUnavailable,
                ),
                (
                    "Add-on list disk usage could not be measured.",
                    TextKey::AddonListDiskUsageUnavailableBrief,
                ),
            ] {
                for (full, brief) in [(diagnostic, ""), ("", diagnostic)] {
                    assert_eq!(
                        health_check_message_text(language, title, full, brief),
                        text(language, key)
                    );
                }
            }
            assert_eq!(
                health_check_title_text(language, title),
                text(language, TextKey::AddonListDiskUsageTitle)
            );
            let localized = health_check_message_text(language, title, message, "");
            assert_eq!(localized.lines().count(), 2);
            assert!(localized.contains("25.000"));
            assert!(localized.contains("250.000"));
            assert!(!localized.contains('{'));
            assert_eq!(
                health_check_message_text(language, title, "", "Add-on list disk usage warning"),
                text(language, TextKey::AddonListDiskUsageBrief)
            );
            if language != UiLanguage::English {
                assert_ne!(localized, message);
            }
            for unknown in [
                "List #x: 25.000 GB used; warning at 25 GB.",
                "Combined: NaN GB used; warning at 250 GB.",
                "future diagnostic",
            ] {
                assert_eq!(
                    health_check_message_text(language, title, unknown, ""),
                    unknown
                );
            }
        }
    }

    #[test]
    fn addon_option_schema_health_is_localized_for_every_language() {
        let message = "The add-on options have changed. Review and republish the list or restore a compatible add-on version.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for (full, brief) in [(message, ""), ("", message)] {
                assert_eq!(
                    health_check_message_text(language, "Add-on media lists", full, brief),
                    text(language, TextKey::AddonOptionSchemaChanged)
                );
            }
        }
    }

    #[test]
    fn selection_review_health_is_localized_for_every_language() {
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for message in [
                "Initial add-on selection is awaiting review",
                "Preview and save the list selection before its first publication or media acquisition.",
            ] {
                for (full, brief) in [(message, ""), ("", message)] {
                    assert_eq!(
                        health_check_message_text(language, "Add-on media lists", full, brief),
                        text(language, TextKey::AddonSelectionReviewRequired)
                    );
                }
            }
        }
    }

    #[test]
    fn preparation_worker_unavailable_health_is_localized_for_every_language() {
        let message = "Media preparation worker is unavailable. Restart the server before retrying preparation.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for (full, brief) in [(message, ""), ("", message)] {
                let localized =
                    health_check_message_text(language, "Add-on media lists", full, brief);
                assert_eq!(
                    localized,
                    text(language, TextKey::PreparationWorkerUnavailable)
                );
                assert_ne!(
                    localized,
                    text(language, TextKey::PreparationProcessRecoveryRequired)
                );
                if language != UiLanguage::English {
                    assert_ne!(localized, message);
                }
            }
        }
    }

    #[test]
    fn preparation_process_recovery_health_is_localized_for_every_language() {
        let message = "Media preparation needs process recovery. Confirm prior provider processes have stopped before recovering retained storage and retrying preparation.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            for (full, brief) in [(message, ""), ("", message)] {
                let localized =
                    health_check_message_text(language, "Add-on media lists", full, brief);
                assert_eq!(
                    localized,
                    text(language, TextKey::PreparationProcessRecoveryRequired)
                );
                assert!(!localized.is_empty());
                if definition.code != UiLanguage::English.code() {
                    assert_ne!(localized, message);
                }
            }
        }
    }

    #[test]
    fn scan_refresh_health_text_is_localized_for_every_language() {
        let message = "Scan refresh state needs attention: 2 unresolved impact resolution(s), 3 stale impact resolution(s), 5 failed playout refresh intent(s), and 7 stale playout refresh intent(s). Review scanner and scheduling logs, then retry the affected scan or playout refresh.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let title = health_check_title_text(language, SCAN_REFRESH_STATE_TITLE);
            let localized = health_check_message_text(
                language,
                SCAN_REFRESH_STATE_TITLE,
                message,
                "17 scan refresh state error(s)",
            );
            assert!(!title.trim().is_empty());
            for count in ["2", "3", "5", "7"] {
                assert!(
                    localized.contains(count),
                    "{}: {localized}",
                    definition.code
                );
            }
            if definition.code != UiLanguage::English.code() {
                assert_ne!(title, SCAN_REFRESH_STATE_TITLE);
                assert!(!localized.starts_with(SCAN_REFRESH_STATE_MESSAGE_PREFIX));
            }
        }
    }

    #[test]
    fn subtitle_encoding_health_is_localized_in_every_supported_culture() {
        let brief = "2 subtitle encoding problem(s); 1 unchecked source(s)";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let title = health_check_title_text(language, "Subtitle Encoding");
            let full = health_check_message_text(language, "Subtitle Encoding", "preflight", brief);
            let short = health_check_message_text(language, "Subtitle Encoding", "", brief);
            assert!(full.contains("UTF-8") && full.contains(".charset"));
            assert!(full.contains('2') && full.contains('1'));
            assert!(!full.contains("{count}") && !full.contains("{unchecked}"));
            assert!(!short.contains("{count}") && !short.contains("{unchecked}"));
            if language != UiLanguage::English {
                assert_ne!(title, "Subtitle Encoding");
            }
        }
    }

    #[test]
    fn subtitle_cleanup_health_text_is_localized_for_every_language() {
        let message = "Subtitle cleanup pending: 3 ownerless subtitle or empty-path sidecar row(s). Automatic cleanup runs hourly. Cached subtitle files are preserved.";
        let brief = "3 subtitle row(s) awaiting cleanup";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let title = health_check_title_text(language, "Subtitle Cleanup");
            let localized = health_check_message_text(language, "Subtitle Cleanup", message, brief);
            let localized_brief =
                health_check_message_text(language, "Subtitle Cleanup", "", brief);
            for value in [&localized, &localized_brief] {
                assert!(value.contains('3'));
                assert!(!value.contains("{count}"));
            }
            if language != UiLanguage::English {
                assert_ne!(title, "Subtitle Cleanup");
                assert_ne!(localized, message);
                assert_ne!(localized_brief, brief);
            }
        }
    }

    #[test]
    fn subtitle_cache_repair_health_text_is_localized_for_every_language() {
        let message = "Subtitle cache repair has not finished. Some cached subtitles may not display. Automatic cache maintenance will retry. If this warning persists, check write access to the subtitle cache and available disk space.";
        let brief = "Subtitle cache repair pending";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let localized = health_check_message_text(language, "Subtitle Cleanup", message, brief);
            let localized_brief =
                health_check_message_text(language, "Subtitle Cleanup", "", brief);
            assert_eq!(
                localized,
                text(language, TextKey::SubtitleCacheRepairPendingMessage)
            );
            assert_eq!(
                localized_brief,
                text(language, TextKey::SubtitleCacheRepairPendingBrief)
            );
            assert!(!localized.trim().is_empty());
            assert!(!localized_brief.trim().is_empty());
            if language != UiLanguage::English {
                assert_ne!(localized, message);
                assert_ne!(localized_brief, brief);
            }
        }
    }

    #[test]
    fn artwork_orphans_health_text_is_localized_for_every_language() {
        let message = "Orphan cleanup pending: 2 actor row(s) and 3 artwork row(s). Automatic cleanup runs hourly. To request cleanup now, use POST /api/maintenance/clean_artwork. Attached records and referenced cached images are preserved.";
        let brief = "2 orphan actor row(s) and 3 orphan artwork row(s)";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let title = health_check_title_text(language, "Artwork Orphans");
            let localized = health_check_message_text(language, "Artwork Orphans", message, brief);
            let localized_brief = health_check_message_text(language, "Artwork Orphans", "", brief);
            for value in [&localized, &localized_brief] {
                assert!(value.contains('2') && value.contains('3'));
                assert!(!value.contains("{actors}") && !value.contains("{artwork}"));
            }
            assert!(localized.contains("POST /api/maintenance/clean_artwork"));
            if language != UiLanguage::English {
                assert_ne!(title, "Artwork Orphans");
                assert_ne!(localized, message);
                assert_ne!(localized_brief, brief);
            }
        }
    }

    #[test]
    fn artwork_cardinality_health_text_is_localized_for_every_language() {
        let message = "Artwork cardinality needs attention: 2 duplicate show artwork row(s), 3 duplicate season artwork row(s), and 5 duplicate episode artwork row(s); projected television counts are 7 published add-on list episode item(s), 11 projection row(s), 13 distinct projected episode(s), 17 complete hierarchy projection(s), and 19 hierarchy episode(s). Refresh or republish the affected add-on television lists.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let title = health_check_title_text(language, ARTWORK_CARDINALITY_TITLE);
            let localized = health_check_message_text(
                language,
                ARTWORK_CARDINALITY_TITLE,
                message,
                "10 duplicate artwork row(s) and 4 projected television cardinality mismatch(es)",
            );
            assert!(!title.trim().is_empty());
            for count in ["2", "3", "5", "7", "11", "13", "17", "19"] {
                assert!(
                    localized.contains(count),
                    "{}: {localized}",
                    definition.code
                );
            }
            if definition.code != UiLanguage::English.code() {
                assert_ne!(title, ARTWORK_CARDINALITY_TITLE);
                assert!(!localized.starts_with(ARTWORK_CARDINALITY_MESSAGE_PREFIX));
            }
        }
    }

    #[test]
    fn hls_live_delivery_health_text_is_localized_for_every_language() {
        let message = "2 channel(s) delivered live HLS media slower than wall time in the last 30 minutes; 1 had not recovered when last observed; 3 channel(s) are using a verified software-encoding and/or lower-quality fallback for up to 24 hours. Review the streaming logs and run the delivery-aware TSDuck playback gate before changing provider settings.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let title = health_check_title_text(language, HLS_LIVE_DELIVERY_TITLE);
            let localized = health_check_message_text(
                language,
                HLS_LIVE_DELIVERY_TITLE,
                message,
                "2 recent live HLS delivery under-run(s)",
            );
            assert!(!title.trim().is_empty());
            for count in ["2", "30", "1", "3", "24"] {
                assert!(
                    localized.contains(count),
                    "{}: {localized}",
                    definition.code
                );
            }
            if definition.code != UiLanguage::English.code() {
                assert_ne!(title, HLS_LIVE_DELIVERY_TITLE);
                assert!(!localized.contains(HLS_LIVE_DELIVERY_SUFFIX));
            }
        }
    }
    #[test]
    fn teletext_authoring_health_configuration_is_localized_without_acceptance_claims() {
        let title = "Teletext authoring configuration";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            assert_eq!(
                health_check_title_text(language, title),
                text(language, TextKey::TeletextAuthoringHealthTitle)
            );
            for key in [
                TextKey::TeletextAuthoringHealthAbsentBrief,
                TextKey::TeletextAuthoringHealthAbsentDetail,
                TextKey::TeletextAuthoringHealthValidBrief,
                TextKey::TeletextAuthoringHealthValidDetail,
                TextKey::TeletextAuthoringHealthInvalidBrief,
                TextKey::TeletextAuthoringHealthInvalidDetail,
                TextKey::TeletextAuthoringHealthUnreadableBrief,
                TextKey::TeletextAuthoringHealthUnreadableDetail,
            ] {
                let canonical = text(UiLanguage::English, key);
                let localized = text(language, key);
                assert!(!localized.is_empty());
                assert_eq!(
                    health_check_message_text(language, title, canonical, canonical),
                    localized
                );
                assert_eq!(
                    health_check_message_text(language, title, "", canonical),
                    localized
                );
                if language != UiLanguage::English {
                    assert_ne!(canonical, localized);
                }
            }
        }
    }
    #[test]
    fn guide_maintenance_health_localizes_bounded_counts_without_leaking_unknown_payloads() {
        let canonical = "Stored guide maintenance: fresh=1, stale=2, unavailable=3, revoked=4; jobs: needs-review=5, owned=6; invalid metadata=7, incomplete=true. This is not stream delivery or client-display evidence.";
        for definition in crate::admin::languages::LANGUAGES {
            let language = UiLanguage::from_config(definition.code);
            let title = "Teletext guide maintenance";
            assert_eq!(
                health_check_title_text(language, title),
                text(language, TextKey::TeletextGuideMaintenanceTitle)
            );
            let localized = teletext_guide_maintenance_message(language, canonical);
            assert!(!localized.contains('{'));
            for value in [
                "1",
                "2",
                "3",
                "4",
                "5",
                "6",
                "7",
                text(language, TextKey::Yes),
            ] {
                assert!(localized.contains(value), "{}", definition.code);
            }
            let missing = format!("{canonical} Missing Base guide refresh authorization: 17. Reprepare the Base guide, request publication and publish explicitly; ordinary audio/video playback remains available.");
            let channels = missing.replace(
                " Missing Base",
                " Check guides on channels: 7, 17.02. Missing Base",
            );
            let localized_channels = teletext_guide_maintenance_message(language, &channels);
            assert!(localized_channels.contains("7, 17.02"));
            assert!(!localized_channels.contains('{'));
            let localized_missing = teletext_guide_maintenance_message(language, &missing);
            assert!(localized_missing.contains(
                &text(language, TextKey::TeletextGuideMissingAuthorization)
                    .replace("{count}", "17")
            ));
            assert!(!localized_missing.contains('{'));
            for input in [
                "synthetic-private-payload".to_owned(),
                format!("{canonical} Check guides on channels: 12, private."),
                format!("{canonical} Check guides on channels: 10.123."),
                format!(
                    "{canonical} Check guides on channels: {}.",
                    ["1"; 17].join(", ")
                ),
                canonical.replace("fresh=1", "fresh=257"),
                canonical.replace("incomplete=true", "incomplete=unknown"),
            ] {
                assert_eq!(
                    teletext_guide_maintenance_message(language, &input),
                    text(language, TextKey::TeletextGuideMaintenanceUnavailable)
                );
            }
            assert_eq!(
                teletext_guide_maintenance_message(
                    language,
                    "No registered guide maintenance origins."
                ),
                text(language, TextKey::TeletextGuideMaintenanceEmpty)
            );
        }
    }
}
