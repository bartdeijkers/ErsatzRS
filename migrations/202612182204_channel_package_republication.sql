-- A provider identity can survive a URL or metadata change. Keep the
-- exact provider checkpoint separate from the operator's list overrides.
-- Older jobs may already hold rejected candidates, so never backfill
-- from those jobs. Verify the projection on the next authorized refresh.
ALTER TABLE "ChannelPackageSource" ADD COLUMN "EntryJson" TEXT NULL;

-- Only one retained list is republished per worker step. The ordinary
-- publication job owns file rollback and the verification scan.
CREATE TABLE "ChannelPackageRepublication" (
    "ChannelId" INTEGER NOT NULL CONSTRAINT "PK_ChannelPackageRepublication" PRIMARY KEY,
    "AddonMediaListId" INTEGER NOT NULL,
    "DraftRevision" INTEGER NOT NULL,
    "TargetRevision" INTEGER NOT NULL,
    CONSTRAINT "FK_ChannelPackageRepublication_ChannelPackageJob_ChannelId"
        FOREIGN KEY ("ChannelId") REFERENCES "ChannelPackageJob" ("ChannelId") ON DELETE CASCADE
);
