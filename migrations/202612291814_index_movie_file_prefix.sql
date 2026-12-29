-- A coarse path prefix shared by Windows and Unix. The scanner still compares
-- the original Path and file stem, including duplicate matches, in Rust.
CREATE INDEX "IX_MediaFile_MoviePrefix"
    ON "MediaFile" (substr(lower(replace(replace(replace(replace(replace(replace("Path", '\', ''), '/', ''), '.', ''), '?', ''), '*', ''), '[', '')), 1, 128));
