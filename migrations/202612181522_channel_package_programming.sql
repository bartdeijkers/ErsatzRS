-- ADR 0152. Only new confirmations authorize automatic programming.
-- Lease times use Unix seconds and the SQLite clock across worker restarts.
CREATE TABLE "ChannelPackageJob" (
    "ChannelId" INTEGER NOT NULL CONSTRAINT "PK_ChannelPackageJob" PRIMARY KEY,
    "Sha256" TEXT NOT NULL,
    "Phase" TEXT NOT NULL DEFAULT 'feed',
    "Lease" TEXT NULL,
    "LeaseUntil" INTEGER NOT NULL DEFAULT 0,
    "EligibleAt" INTEGER NOT NULL DEFAULT 0,
    "Attempts" INTEGER NOT NULL DEFAULT 0,
    "Issue" TEXT NULL,
    CONSTRAINT "FK_ChannelPackageJob_ChannelPackage_ChannelId"
        FOREIGN KEY ("ChannelId") REFERENCES "ChannelPackage" ("ChannelId") ON DELETE CASCADE
);
CREATE INDEX "IX_ChannelPackageJob_EligibleAt" ON "ChannelPackageJob" ("EligibleAt")
    WHERE "Phase" NOT IN ('ready', 'failed');

-- Keep the publisher's item key and position independent of provider identity.
-- Two slots may deliberately schedule the same scanned item.
CREATE TABLE "ChannelPackageProgramme" (
    "ChannelId" INTEGER NOT NULL,
    "ItemId" TEXT NOT NULL,
    "Position" INTEGER NOT NULL,
    "SourceUrl" TEXT NOT NULL,
    "Title" TEXT NULL,
    "AddonId" TEXT NULL,
    "ProviderId" TEXT NULL,
    "EntryJson" TEXT NULL,
    "Issue" TEXT NULL,
    "Resolved" INTEGER NOT NULL DEFAULT 0,
    CONSTRAINT "PK_ChannelPackageProgramme" PRIMARY KEY ("ChannelId", "ItemId"),
    CONSTRAINT "FK_ChannelPackageProgramme_ChannelPackageJob_ChannelId"
        FOREIGN KEY ("ChannelId") REFERENCES "ChannelPackageJob" ("ChannelId") ON DELETE CASCADE
);
CREATE UNIQUE INDEX "IX_ChannelPackageProgramme_ChannelId_Position"
    ON "ChannelPackageProgramme" ("ChannelId", "Position");
CREATE INDEX "IX_ChannelPackageProgramme_ChannelId_Resolved_Position"
    ON "ChannelPackageProgramme" ("ChannelId", "Resolved", "Position");
CREATE INDEX "IX_ChannelPackageProgramme_ChannelId_AddonId_ProviderId"
    ON "ChannelPackageProgramme" ("ChannelId", "AddonId", "ProviderId");

-- Never look up or adopt another list by its source URL or display name.
CREATE TABLE "ChannelPackageList" (
    "ChannelId" INTEGER NOT NULL,
    "AddonId" TEXT NOT NULL,
    "AddonMediaListId" INTEGER NULL,
    "DraftRevision" INTEGER NOT NULL,
    "Issue" TEXT NULL,
    CONSTRAINT "PK_ChannelPackageList" PRIMARY KEY ("ChannelId", "AddonId"),
    CONSTRAINT "FK_ChannelPackageList_ChannelPackageJob_ChannelId"
        FOREIGN KEY ("ChannelId") REFERENCES "ChannelPackageJob" ("ChannelId") ON DELETE CASCADE,
    CONSTRAINT "FK_ChannelPackageList_AddonMediaList_AddonMediaListId"
        FOREIGN KEY ("AddonMediaListId") REFERENCES "AddonMediaList" ("Id") ON DELETE SET NULL
);
CREATE UNIQUE INDEX "IX_ChannelPackageList_AddonMediaListId"
    ON "ChannelPackageList" ("AddonMediaListId");
