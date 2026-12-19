-- ADR 0152. Pair the ordered playable programme keys with their actual
-- playlist rows, including repeated uses of one media item. A legacy pair
-- with different overrides cannot be identified safely by media ID alone.
-- Leave it unbound so refresh preserves the local playlist on conflict.
ALTER TABLE "ChannelPackagePlayout" ADD COLUMN "OrderedSlots" TEXT NULL;

UPDATE "ChannelPackagePlayout" AS p SET "OrderedSlots" = (
    SELECT json_group_array("Id") FROM (
        SELECT "Id" FROM "PlaylistItem" WHERE "PlaylistId" = p."PlaylistId"
        ORDER BY "Index", "Id"
    )
)
WHERE p."PlaylistId" IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM "PlaylistItem" WHERE "PlaylistId" = p."PlaylistId"
    GROUP BY "MediaItemId"
    HAVING COUNT(DISTINCT json_array(
        "IncludeInProgramGuide", "PlaybackOrder", "PlayAll", "Count",
        "PreferredAudioLanguageCode", "PreferredAudioTitle",
        "PreferredSubtitleLanguageCode", "SubtitleMode", "MediaVersionId",
        "VideoStreamIndex", "AudioStreamIndex", "SubtitleStreamIndex"
    )) > 1
);
