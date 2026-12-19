-- ADR 0152. Keep the approved bundled programme checkpoints while a
-- replacement is pending or rejected. The last attempt remains inspectable
-- in ChannelPackageProgramme. Never backfill from a possibly rejected job.
CREATE TABLE "ChannelPackageRetainedProgramme" (
    "ChannelId" INTEGER NOT NULL,
    "Sha256" TEXT NOT NULL,
    "ItemId" TEXT NOT NULL,
    "Position" INTEGER NOT NULL,
    "SourceUrl" TEXT NOT NULL,
    "Title" TEXT NULL,
    "AddonId" TEXT NULL,
    "ProviderId" TEXT NULL,
    "EntryJson" TEXT NULL,
    "Issue" TEXT NULL,
    CONSTRAINT "PK_ChannelPackageRetainedProgramme" PRIMARY KEY ("ChannelId", "ItemId"),
    CONSTRAINT "FK_ChannelPackageRetainedProgramme_ChannelPackage_ChannelId"
        FOREIGN KEY ("ChannelId") REFERENCES "ChannelPackage" ("ChannelId") ON DELETE CASCADE
);
CREATE UNIQUE INDEX "IX_ChannelPackageRetainedProgramme_ChannelId_Position"
    ON "ChannelPackageRetainedProgramme" ("ChannelId", "Position");
