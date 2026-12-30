-- Keep the owner precedence in sync with subtitle input and font lookups.
-- A media item may have multiple versions, ordered by the row ID.
CREATE INDEX "IX_MediaVersion_ExtractionItem" ON "MediaVersion" (
    COALESCE("EpisodeId", "MovieId", "MusicVideoId", "OtherVideoId")
);
