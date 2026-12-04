-- ADR 0141. These request and event ledgers are an ErsatzRS extension.
-- MediaItemId is a historical identity: deleting media must preserve the
-- original submission, its idempotency key and subsequent failure events.
CREATE TABLE "JukeboxRequest" (
    "Id" INTEGER NOT NULL CONSTRAINT "PK_JukeboxRequest" PRIMARY KEY AUTOINCREMENT,
    "ChannelId" INTEGER NOT NULL,
    "MediaItemId" INTEGER NOT NULL,
    "SourceId" TEXT NOT NULL,
    "RequesterId" TEXT NOT NULL,
    "IdempotencyKey" TEXT NOT NULL,
    "CreatedAt" TEXT NOT NULL,
    "UpdatedAt" TEXT NOT NULL,
    "ExpiresAt" TEXT NOT NULL,
    "QueuePosition" INTEGER NULL,
    "SchedulingAttempts" INTEGER NOT NULL DEFAULT 0 CHECK ("SchedulingAttempts">=0),
    "RetryAfter" TEXT NULL,
    "PlayoutItemId" INTEGER NULL,
    "ScheduledStart" TEXT NULL,
    "ScheduledFinish" TEXT NULL,
    "State" TEXT NOT NULL CHECK ("State" IN
        ('Pending','Accepted','Rejected','Queued','Playing','Played','Cancelled','Expired','Failed')),
    "Reason" TEXT NULL,
    CONSTRAINT "FK_JukeboxRequest_Channel_ChannelId" FOREIGN KEY ("ChannelId") REFERENCES "Channel" ("Id") ON DELETE CASCADE
);

CREATE UNIQUE INDEX "IX_JukeboxRequest_ChannelId_SourceId_IdempotencyKey"
    ON "JukeboxRequest" ("ChannelId", "SourceId", "IdempotencyKey");
CREATE UNIQUE INDEX "IX_JukeboxRequest_ChannelId_MediaItemId_Active"
    ON "JukeboxRequest" ("ChannelId", "MediaItemId")
    WHERE "State" IN ('Pending','Accepted','Queued','Playing');
CREATE UNIQUE INDEX "IX_JukeboxRequest_ChannelId_QueuePosition"
    ON "JukeboxRequest" ("ChannelId", "QueuePosition");
CREATE UNIQUE INDEX "IX_JukeboxRequest_PlayoutItemId" ON "JukeboxRequest" ("PlayoutItemId")
    WHERE "PlayoutItemId" IS NOT NULL;
CREATE INDEX "IX_JukeboxRequest_ChannelId_SourceId_CreatedAt"
    ON "JukeboxRequest" ("ChannelId", "SourceId", "CreatedAt");
CREATE INDEX "IX_JukeboxRequest_ChannelId_ExpiresAt"
    ON "JukeboxRequest" ("ChannelId", "ExpiresAt") WHERE "State" IN ('Pending','Accepted');

CREATE TABLE "JukeboxEvent" (
    "Id" INTEGER NOT NULL CONSTRAINT "PK_JukeboxEvent" PRIMARY KEY AUTOINCREMENT,
    "RequestId" INTEGER NOT NULL,
    "State" TEXT NOT NULL,
    "OccurredAt" TEXT NOT NULL,
    "Reason" TEXT NULL,
    CONSTRAINT "FK_JukeboxEvent_JukeboxRequest_RequestId" FOREIGN KEY ("RequestId") REFERENCES "JukeboxRequest" ("Id") ON DELETE CASCADE
);
CREATE INDEX "IX_JukeboxEvent_RequestId" ON "JukeboxEvent" ("RequestId");

-- Append the event inside the writer transaction. The event id also supplies
-- a monotonic position to approvals, including approvals in the same instant.
CREATE TRIGGER "JukeboxRequestSubmitted" AFTER INSERT ON "JukeboxRequest"
BEGIN
    INSERT INTO "JukeboxEvent" ("RequestId", "State", "OccurredAt", "Reason")
    VALUES (NEW."Id", NEW."State", NEW."UpdatedAt", NEW."Reason");
END;
CREATE TRIGGER "JukeboxRequestTransition" AFTER UPDATE OF "State" ON "JukeboxRequest"
WHEN NEW."State" <> OLD."State"
BEGIN
    INSERT INTO "JukeboxEvent" ("RequestId", "State", "OccurredAt", "Reason")
    VALUES (NEW."Id", NEW."State", NEW."UpdatedAt", NEW."Reason");
    UPDATE "JukeboxRequest" SET "QueuePosition" = last_insert_rowid()
    WHERE "Id" = NEW."Id" AND NEW."State" = 'Accepted';
END;

ALTER TABLE "PlayoutItem" ADD COLUMN "JukeboxRequestId" INTEGER NULL
    CONSTRAINT "FK_PlayoutItem_JukeboxRequest_JukeboxRequestId"
    REFERENCES "JukeboxRequest" ("Id") ON DELETE SET NULL;
CREATE UNIQUE INDEX "IX_PlayoutItem_JukeboxRequestId" ON "PlayoutItem" ("JukeboxRequestId")
    WHERE "JukeboxRequestId" IS NOT NULL;

-- A claim is the insertion of the final materialized row by the playout
-- writer. An invalid or competing claim aborts the insert and its event.
CREATE TRIGGER "JukeboxRequestClaimed" AFTER INSERT ON "PlayoutItem"
WHEN NEW."JukeboxRequestId" IS NOT NULL
BEGIN
    SELECT CASE WHEN NOT EXISTS (
        SELECT 1 FROM "JukeboxRequest" AS r
        JOIN "Playout" AS p ON p."ChannelId" = r."ChannelId"
        WHERE r."Id" = NEW."JukeboxRequestId" AND r."State" = 'Accepted'
          AND (r."RetryAfter" IS NULL OR julianday(r."RetryAfter") <= julianday('now'))
          AND julianday(r."ExpiresAt") > julianday('now')
          AND julianday(r."ExpiresAt") > julianday(NEW."Start")
          AND r."MediaItemId" = NEW."MediaItemId" AND p."Id" = NEW."PlayoutId"
    ) THEN RAISE(ABORT, 'invalid jukebox claim') END;
    UPDATE "JukeboxRequest" SET "State" = 'Queued', "PlayoutItemId" = NEW."Id", "RetryAfter" = NULL,
        "ScheduledStart" = NEW."Start", "ScheduledFinish" = NEW."Finish",
        "UpdatedAt" = STRFTIME('%Y-%m-%d %H:%M:%f', 'now')
    WHERE "Id" = NEW."JukeboxRequestId";
END;

CREATE TABLE "JukeboxChannel" (
    "ChannelId" INTEGER NOT NULL CONSTRAINT "PK_JukeboxChannel" PRIMARY KEY,
    "CollectionId" INTEGER NOT NULL,
    CONSTRAINT "FK_JukeboxChannel_Channel_ChannelId" FOREIGN KEY ("ChannelId") REFERENCES "Channel" ("Id") ON DELETE CASCADE,
    CONSTRAINT "FK_JukeboxChannel_Collection_CollectionId" FOREIGN KEY ("CollectionId") REFERENCES "Collection" ("Id") ON DELETE CASCADE
);
CREATE INDEX "IX_JukeboxChannel_CollectionId" ON "JukeboxChannel" ("CollectionId");

-- Correlated lookups select one metadata/version row per video. Additional
-- versions or artist credits must never multiply a viewer's search results.
CREATE VIEW "JukeboxCatalog" AS
SELECT c."ChannelId", v."Id" AS "MediaItemId", v."ArtistId",
       COALESCE(NULLIF(m."Title", ''), CAST(v."Id" AS TEXT)) AS "Title",
       COALESCE((SELECT am."Title" FROM "ArtistMetadata" am WHERE am."ArtistId"=v."ArtistId"
                 ORDER BY am."Id" LIMIT 1), '') AS "Artist",
       version."Duration"
FROM "JukeboxChannel" c
JOIN "CollectionItem" ci ON ci."CollectionId"=c."CollectionId"
JOIN "MediaItem" i ON i."Id"=ci."MediaItemId" AND i."State" IN (0,3)
JOIN "MusicVideo" v ON v."Id"=i."Id"
LEFT JOIN "MusicVideoMetadata" m ON m."Id"=(
    SELECT mm."Id" FROM "MusicVideoMetadata" mm WHERE mm."MusicVideoId"=v."Id" ORDER BY mm."Id" LIMIT 1
)
JOIN "MediaVersion" version ON version."Id"=(
    SELECT mv."Id" FROM "MediaVersion" mv WHERE mv."MusicVideoId"=v."Id"
    AND EXISTS (SELECT 1 FROM "MediaFile" mf WHERE mf."MediaVersionId"=mv."Id" AND LENGTH(TRIM(mf."Path"))>0)
    ORDER BY mv."Id" LIMIT 1
);

-- Primary identities, displayed artist names and additional credits all
-- participate in the same repeat rule for ordinary and requested videos.
CREATE VIEW "JukeboxArtistCredit" ("MediaItemId","ArtistKey") AS
SELECT "Id", 'artist:' || "ArtistId" FROM "MusicVideo"
UNION ALL
SELECT v."Id", 'name:' || LOWER(TRIM(a."Title")) FROM "MusicVideo" v
JOIN "ArtistMetadata" a ON a."ArtistId"=v."ArtistId" WHERE LENGTH(TRIM(a."Title"))>0
UNION ALL
SELECT m."MusicVideoId", 'name:' || LOWER(TRIM(a."Name")) FROM "MusicVideoMetadata" m
JOIN "MusicVideoArtist" a ON a."MusicVideoMetadataId"=m."Id" WHERE LENGTH(TRIM(a."Name"))>0;

-- A removed library identity cannot become playable again for an outstanding
-- admission. A transient provider outage leaves the request eligible for retry.
CREATE INDEX "IX_JukeboxRequest_MediaItemId_Unclaimed" ON "JukeboxRequest" ("MediaItemId")
    WHERE "State" IN ('Pending','Accepted');
CREATE TRIGGER "JukeboxMusicVideoRemoved" AFTER DELETE ON "MusicVideo"
BEGIN
    UPDATE "JukeboxRequest" SET "State"='Failed', "Reason"='media_removed',
        "UpdatedAt"=STRFTIME('%Y-%m-%d %H:%M:%f', 'now')
    WHERE "MediaItemId"=OLD."Id" AND "State" IN ('Pending','Accepted');
END;

CREATE TABLE "JukeboxSource" (
    "Id" TEXT NOT NULL CONSTRAINT "PK_JukeboxSource" PRIMARY KEY,
    "KeyDigest" BLOB NOT NULL CHECK (LENGTH("KeyDigest")=32)
);
CREATE UNIQUE INDEX "IX_JukeboxSource_KeyDigest" ON "JukeboxSource" ("KeyDigest");

CREATE TABLE "JukeboxSourceChannel" (
    "SourceId" TEXT NOT NULL,
    "ChannelId" INTEGER NOT NULL,
    "CanSubmit" INTEGER NOT NULL DEFAULT 0,
    "CanCancel" INTEGER NOT NULL DEFAULT 0,
    "AutomaticApproval" INTEGER NOT NULL DEFAULT 0,
    CONSTRAINT "PK_JukeboxSourceChannel" PRIMARY KEY ("SourceId","ChannelId"),
    CONSTRAINT "FK_JukeboxSourceChannel_Source" FOREIGN KEY ("SourceId") REFERENCES "JukeboxSource" ("Id") ON DELETE CASCADE,
    CONSTRAINT "FK_JukeboxSourceChannel_Channel" FOREIGN KEY ("ChannelId") REFERENCES "Channel" ("Id") ON DELETE CASCADE
);
CREATE INDEX "IX_JukeboxSourceChannel_ChannelId" ON "JukeboxSourceChannel" ("ChannelId");
