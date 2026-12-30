-- Restore the reverse lookup lost when CollectionItem gained its own row ID.
-- Media deletion can cascade through every collection and playback override.
CREATE INDEX "IX_CollectionItem_MediaItemId"
    ON "CollectionItem" ("MediaItemId");
