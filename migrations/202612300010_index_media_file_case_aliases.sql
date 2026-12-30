-- An exact PathHash miss can still identify a case-only episode alias.
-- Keep distinct files and let the scanner verify the filesystem identity.
CREATE INDEX "IX_MediaFile_PathNoCase" ON "MediaFile" ("Path" COLLATE NOCASE);
