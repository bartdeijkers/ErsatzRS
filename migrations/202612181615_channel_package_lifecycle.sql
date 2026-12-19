-- ADR 0152. Revisions fence stale admin forms independently of the ZIP
-- digest (an HTTPS feed can change while its ZIP remains unchanged).
ALTER TABLE "ChannelPackage" ADD COLUMN "Revision" INTEGER NOT NULL DEFAULT 1;
ALTER TABLE "ChannelPackage" ADD COLUMN "IsRemote" INTEGER NULL;
ALTER TABLE "ChannelPackage" ADD COLUMN "RefreshAt" INTEGER NULL;
ALTER TABLE "ChannelPackage" ADD COLUMN "PendingArchive" BLOB NULL;
ALTER TABLE "ChannelPackage" ADD COLUMN "PendingSha256" TEXT NULL;
ALTER TABLE "ChannelPackage" ADD COLUMN "PendingRemote" INTEGER NULL;
CREATE INDEX "IX_ChannelPackage_RefreshAt" ON "ChannelPackage" ("RefreshAt")
    WHERE "RefreshAt" IS NOT NULL;
CREATE INDEX "IX_ChannelPackage_IsRemote" ON "ChannelPackage" ("IsRemote")
    WHERE "IsRemote" IS NULL;

-- Map each distinct provider source to its own scanned library. Adding
-- programmes never republishes an operator-edited list or removes old media.
CREATE TABLE "ChannelPackageSource" (
    "ChannelId" INTEGER NOT NULL,
    "AddonId" TEXT NOT NULL,
    "ProviderId" TEXT NOT NULL,
    "AddonMediaListId" INTEGER NULL,
    "MediaItemId" INTEGER NULL,
    CONSTRAINT "PK_ChannelPackageSource" PRIMARY KEY ("ChannelId","AddonId","ProviderId"),
    CONSTRAINT "FK_ChannelPackageSource_ChannelPackage_ChannelId"
        FOREIGN KEY ("ChannelId") REFERENCES "ChannelPackage" ("ChannelId") ON DELETE CASCADE,
    CONSTRAINT "FK_ChannelPackageSource_AddonMediaList_AddonMediaListId"
        FOREIGN KEY ("AddonMediaListId") REFERENCES "AddonMediaList" ("Id") ON DELETE SET NULL,
    CONSTRAINT "FK_ChannelPackageSource_MediaItem_MediaItemId"
        FOREIGN KEY ("MediaItemId") REFERENCES "MediaItem" ("Id") ON DELETE SET NULL
);
CREATE INDEX "IX_ChannelPackageSource_AddonMediaListId" ON "ChannelPackageSource" ("AddonMediaListId");
CREATE INDEX "IX_ChannelPackageSource_MediaItemId" ON "ChannelPackageSource" ("MediaItemId");

-- Keep the last accepted snapshot separate from the worker checkpoints.
-- Inactive positions can overlap the new rotation and retain their identity.
CREATE TABLE "ChannelPackageItem" (
    "ChannelId" INTEGER NOT NULL,
    "ItemId" TEXT NOT NULL,
    "Active" INTEGER NOT NULL,
    "Position" INTEGER NOT NULL,
    "MediaItemId" INTEGER NULL,
    "AddonId" TEXT NULL,
    "ProviderId" TEXT NULL,
    "Issue" TEXT NULL,
    CONSTRAINT "PK_ChannelPackageItem" PRIMARY KEY ("ChannelId","ItemId"),
    CONSTRAINT "FK_ChannelPackageItem_ChannelPackage_ChannelId"
        FOREIGN KEY ("ChannelId") REFERENCES "ChannelPackage" ("ChannelId") ON DELETE CASCADE,
    CONSTRAINT "FK_ChannelPackageItem_MediaItem_MediaItemId"
        FOREIGN KEY ("MediaItemId") REFERENCES "MediaItem" ("Id") ON DELETE SET NULL
);
CREATE INDEX "IX_ChannelPackageItem_ChannelId_Active_Position"
    ON "ChannelPackageItem" ("ChannelId","Active","Position");
CREATE INDEX "IX_ChannelPackageItem_MediaItemId" ON "ChannelPackageItem" ("MediaItemId");

-- Recover the exact P11D mapping from the activated package playlist.
-- The ordinal excludes unresolved slots, unlike the stored feed position.
WITH "Played" AS (
    SELECT p.*, ROW_NUMBER() OVER (PARTITION BY p."ChannelId" ORDER BY p."Position") - 1 AS "Slot"
    FROM "ChannelPackageProgramme" p WHERE p."Issue" IS NULL
)
INSERT INTO "ChannelPackageSource" ("ChannelId","AddonId","ProviderId","AddonMediaListId","MediaItemId")
SELECT p."ChannelId", p."AddonId", p."ProviderId", c."AddonMediaListId", MIN(j.value)
FROM "Played" p
JOIN "ChannelPackagePlayout" a ON a."ChannelId"=p."ChannelId" AND a."Activated"=1
JOIN json_each(a."OrderedMedia") j ON j.key=p."Slot"
JOIN "MediaItem" m ON m."Id"=j.value
JOIN "ChannelPackageList" c ON c."ChannelId"=p."ChannelId" AND c."AddonId"=p."AddonId"
GROUP BY p."ChannelId",p."AddonId",p."ProviderId",c."AddonMediaListId";

INSERT INTO "ChannelPackageItem" ("ChannelId","ItemId","Active","Position","MediaItemId","AddonId","ProviderId","Issue")
SELECT p."ChannelId",p."ItemId",1,p."Position",s."MediaItemId",p."AddonId",p."ProviderId",p."Issue"
FROM "ChannelPackageProgramme" p
JOIN "ChannelPackagePlayout" a ON a."ChannelId"=p."ChannelId" AND a."Activated"=1
LEFT JOIN "ChannelPackageSource" s ON s."ChannelId"=p."ChannelId"
    AND s."AddonId"=p."AddonId" AND s."ProviderId"=p."ProviderId";
