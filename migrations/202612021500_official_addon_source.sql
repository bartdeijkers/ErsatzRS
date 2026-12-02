-- ADR 0118: the profile keeps its decision even when the source is removed.
-- Only the host creates OfficialAddonFirstStart on a genuinely empty schema.
CREATE TABLE "OfficialAddonSource" (
    "Id" INTEGER NOT NULL CONSTRAINT "PK_OfficialAddonSource" PRIMARY KEY CHECK ("Id" = 1),
    "State" TEXT NOT NULL CHECK ("State" IN ('pending', 'existing', 'active', 'removed')),
    "Enabled" INTEGER NOT NULL DEFAULT 0,
    "AutomaticUpdates" INTEGER NOT NULL DEFAULT 0,
    "Version" TEXT NULL,
    "ArchiveSha256" TEXT NULL,
    "Generation" INTEGER NOT NULL DEFAULT 0
);
INSERT INTO "OfficialAddonSource" ("Id", "State")
    SELECT 1, CASE WHEN EXISTS (
        SELECT 1 FROM sqlite_schema WHERE name = 'OfficialAddonFirstStart' AND type = 'table'
    ) THEN 'pending' ELSE 'existing' END;
DROP TABLE IF EXISTS "OfficialAddonFirstStart";
