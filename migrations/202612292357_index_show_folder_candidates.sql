-- SQLite lower() is ASCII-only. Keep non-ASCII and embedded-NUL paths in
-- the fallback bucket so the scanner can normalize them in Rust.
CREATE INDEX "IX_LibraryFolder_ShowPath" ON "LibraryFolder" (
    CASE WHEN instr("Path", char(0)) > 0 OR "Path" GLOB '*[^ -~]*' THEN ''
         ELSE lower(rtrim(replace("Path", '\', '/'), '/')) END
);
