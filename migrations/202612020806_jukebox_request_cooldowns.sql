-- ADR 0143. Existing editions inherit the producer settings and existing
-- adapter-only channels continue to use the host's built-in defaults.
ALTER TABLE "JukeboxEdition" ADD COLUMN "VideoCooldownMinutes" INTEGER
    CHECK ("VideoCooldownMinutes" IS NULL OR (typeof("VideoCooldownMinutes") = 'integer'
        AND "VideoCooldownMinutes" BETWEEN 0 AND 2147483647));
ALTER TABLE "JukeboxEdition" ADD COLUMN "ArtistCooldownMinutes" INTEGER
    CHECK ("ArtistCooldownMinutes" IS NULL OR (typeof("ArtistCooldownMinutes") = 'integer'
        AND "ArtistCooldownMinutes" BETWEEN 0 AND 2147483647));

-- One policy per playable clip, even when multiple CollectionItem rows have
-- different track selections. Reassigning a viewer code preserves ownership.
CREATE TABLE "JukeboxItemCooldown" (
    "CollectionId" INTEGER NOT NULL,
    "MediaItemId" INTEGER NOT NULL,
    "VideoCooldownMinutes" INTEGER NOT NULL
        CHECK (typeof("VideoCooldownMinutes") = 'integer'
            AND "VideoCooldownMinutes" BETWEEN 0 AND 2147483647),
    CONSTRAINT "PK_JukeboxItemCooldown" PRIMARY KEY ("CollectionId", "MediaItemId"),
    CONSTRAINT "FK_JukeboxItemCooldown_JukeboxEdition_CollectionId"
        FOREIGN KEY ("CollectionId") REFERENCES "JukeboxEdition" ("CollectionId") ON DELETE CASCADE,
    CONSTRAINT "FK_JukeboxItemCooldown_MusicVideo_MediaItemId"
        FOREIGN KEY ("MediaItemId") REFERENCES "MusicVideo" ("Id") ON DELETE CASCADE
);
CREATE INDEX "IX_JukeboxItemCooldown_MediaItemId" ON "JukeboxItemCooldown" ("MediaItemId");

-- A Block refresh and the regular playout trim discard elapsed timeline rows.
-- Retain only the latest start per identity so longer settings survive both
-- pruning and later increases to the operator's configured interval.
CREATE TABLE "JukeboxLastVideoStart" (
    "ChannelId" INTEGER NOT NULL,
    "MediaItemId" INTEGER NOT NULL,
    "Start" TEXT NOT NULL,
    CONSTRAINT "PK_JukeboxLastVideoStart" PRIMARY KEY ("ChannelId", "MediaItemId"),
    CONSTRAINT "FK_JukeboxLastVideoStart_Channel_ChannelId" FOREIGN KEY ("ChannelId") REFERENCES "Channel" ("Id") ON DELETE CASCADE
);

CREATE TABLE "JukeboxLastArtistStart" (
    "ChannelId" INTEGER NOT NULL,
    "ArtistKey" TEXT NOT NULL,
    "Start" TEXT NOT NULL,
    CONSTRAINT "PK_JukeboxLastArtistStart" PRIMARY KEY ("ChannelId", "ArtistKey"),
    CONSTRAINT "FK_JukeboxLastArtistStart_Channel_ChannelId" FOREIGN KEY ("ChannelId") REFERENCES "Channel" ("Id") ON DELETE CASCADE
);

-- Earlier versions retain confirmed requested plays in the ledger even after
-- their timeline rows are removed. Ordinary starts still on the timeline are
-- already read directly by both scheduling paths.
INSERT INTO "JukeboxLastVideoStart" ("ChannelId", "MediaItemId", "Start")
SELECT "ChannelId", "MediaItemId", MAX("ScheduledStart")
FROM "JukeboxRequest" r WHERE "ScheduledStart" IS NOT NULL AND EXISTS (
    SELECT 1 FROM "JukeboxEvent" e WHERE e."RequestId"=r."Id" AND e."State" IN ('Playing','Played'))
GROUP BY "ChannelId", "MediaItemId";

INSERT INTO "JukeboxLastArtistStart" ("ChannelId", "ArtistKey", "Start")
SELECT v."ChannelId", c."ArtistKey", MAX(v."Start")
FROM "JukeboxLastVideoStart" v JOIN "JukeboxArtistCredit" c ON c."MediaItemId"=v."MediaItemId"
WHERE c."ArtistKey" IS NOT NULL GROUP BY v."ChannelId", c."ArtistKey";

CREATE TRIGGER "JukeboxRememberElapsedStart" BEFORE DELETE ON "PlayoutItem"
WHEN OLD."Start" <= STRFTIME('%Y-%m-%d %H:%M:%f','now')
  AND EXISTS (SELECT 1 FROM "Playout" p JOIN "JukeboxChannel" j ON j."ChannelId"=p."ChannelId"
              WHERE p."Id"=OLD."PlayoutId")
  AND EXISTS (SELECT 1 FROM "MusicVideo" WHERE "Id"=OLD."MediaItemId")
BEGIN
    INSERT INTO "JukeboxLastVideoStart" ("ChannelId","MediaItemId","Start")
    SELECT p."ChannelId", OLD."MediaItemId", OLD."Start" FROM "Playout" p WHERE p."Id"=OLD."PlayoutId"
    ON CONFLICT ("ChannelId","MediaItemId") DO UPDATE SET "Start"=excluded."Start"
    WHERE excluded."Start">"JukeboxLastVideoStart"."Start";

    INSERT INTO "JukeboxLastArtistStart" ("ChannelId","ArtistKey","Start")
    SELECT p."ChannelId", c."ArtistKey", OLD."Start" FROM "Playout" p JOIN "JukeboxArtistCredit" c
      ON c."MediaItemId"=OLD."MediaItemId" WHERE p."Id"=OLD."PlayoutId" AND c."ArtistKey" IS NOT NULL
    ON CONFLICT ("ChannelId","ArtistKey") DO UPDATE SET "Start"=excluded."Start"
    WHERE excluded."Start">"JukeboxLastArtistStart"."Start";
END;

-- SQLite applies the child cascade after removing its parent. Delete the
-- timeline while its channel can still be resolved for elapsed-start capture.
CREATE TRIGGER "JukeboxRetirePlayout" BEFORE DELETE ON "Playout"
WHEN EXISTS (SELECT 1 FROM "JukeboxChannel" WHERE "ChannelId"=OLD."ChannelId")
BEGIN
    DELETE FROM "PlayoutItem" WHERE "PlayoutId"=OLD."Id";
END;
