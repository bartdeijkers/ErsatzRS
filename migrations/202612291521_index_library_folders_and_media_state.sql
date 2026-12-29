-- Keep exact folder lookups ordered by rowid for duplicate paths. Windows
-- case aliases still use the separate NOCASE lookup and filesystem check.
CREATE INDEX "IX_LibraryFolder_LibraryPathId_Path"
    ON "LibraryFolder" ("LibraryPathId", "Path");

-- Exclude normal items from the index maintained during library scans.
-- The revision query separately specifies which states contribute to its count.
CREATE INDEX "IX_MediaItem_State"
    ON "MediaItem" ("State") WHERE "State" <> 0;
