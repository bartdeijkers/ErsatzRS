-- ADR 0152. Package programmes can leave and return independently of
-- their media. Retain the original playlist row identity and operator
-- selections while an entry is absent, including repeated uses of a stream.
-- PlaylistItemId is an identity to restore, not a reference to a live row.
CREATE TABLE "ChannelPackageInactiveSlot" (
    "ChannelId" INTEGER NOT NULL,
    "ItemId" TEXT NOT NULL,
    "PlaylistItemId" INTEGER NOT NULL,
    "MediaItemId" INTEGER NOT NULL,
    "IncludeInProgramGuide" INTEGER NOT NULL,
    "PlaybackOrder" INTEGER NOT NULL,
    "PlayAll" INTEGER NOT NULL,
    "Count" INTEGER NULL,
    "PreferredAudioLanguageCode" TEXT NULL,
    "PreferredAudioTitle" TEXT NULL,
    "PreferredSubtitleLanguageCode" TEXT NULL,
    "SubtitleMode" INTEGER NULL,
    "MediaVersionId" INTEGER NULL,
    "VideoStreamIndex" INTEGER NULL,
    "AudioStreamIndex" INTEGER NULL,
    "SubtitleStreamIndex" INTEGER NULL,
    CONSTRAINT "PK_ChannelPackageInactiveSlot" PRIMARY KEY ("ChannelId", "ItemId"),
    CONSTRAINT "FK_ChannelPackageInactiveSlot_ChannelPackagePlayout_ChannelId"
        FOREIGN KEY ("ChannelId") REFERENCES "ChannelPackagePlayout" ("ChannelId") ON DELETE CASCADE
);
CREATE UNIQUE INDEX "IX_ChannelPackageInactiveSlot_PlaylistItemId"
    ON "ChannelPackageInactiveSlot" ("PlaylistItemId");
