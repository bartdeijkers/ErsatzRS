CREATE TABLE "JukeboxOnAirRequest" (
    "RequestId" INTEGER NOT NULL CONSTRAINT "PK_JukeboxOnAirRequest" PRIMARY KEY,
    "ChannelId" INTEGER NOT NULL,
    "CollectionId" INTEGER NOT NULL,
    "Code" TEXT NOT NULL CHECK ("Code" GLOB '[0-9][0-9][0-9]'),
    "StartMs" INTEGER NOT NULL,
    CONSTRAINT "FK_JukeboxOnAirRequest_JukeboxRequest" FOREIGN KEY ("RequestId")
        REFERENCES "JukeboxRequest" ("Id") ON DELETE CASCADE
);

CREATE INDEX "IX_JukeboxOnAirRequest_ChannelId_StartMs"
    ON "JukeboxOnAirRequest" ("ChannelId", "StartMs");

-- Capture the public code at first approval, in the same transaction. An API
-- retry or a playback retry cannot announce the same request again.
CREATE TRIGGER "JukeboxAnnounceAcceptedRequest" AFTER UPDATE OF "State" ON "JukeboxRequest"
WHEN OLD."State"='Pending' AND NEW."State"='Accepted'
BEGIN
    DELETE FROM "JukeboxOnAirRequest"
    WHERE "ChannelId"=NEW."ChannelId"
        AND "StartMs" <= CAST(unixepoch(NEW."UpdatedAt",'subsec')*1000 AS INTEGER) - 3000;

    INSERT INTO "JukeboxOnAirRequest" ("RequestId", "ChannelId", "CollectionId", "Code", "StartMs")
    SELECT NEW."Id", NEW."ChannelId", v."CollectionId", json_extract(entry.value,'$.code'),
        MAX(CAST(unixepoch(NEW."UpdatedAt",'subsec')*1000 AS INTEGER), COALESCE((
            SELECT MAX(n."StartMs")+3000 FROM "JukeboxOnAirRequest" n
            WHERE n."ChannelId"=NEW."ChannelId"
        ), 0))
    FROM "PublishedJukeboxViewer" v
    JOIN "JukeboxEditionTicker" g ON g."CollectionId"=v."CollectionId"
    CROSS JOIN json_each(v."Document",'$.entries') entry
    WHERE v."ChannelId"=NEW."ChannelId"
        AND v."CollectionId"=COALESCE(NEW."JukeboxCollectionId",v."DefaultCollectionId")
        AND json_extract(entry.value,'$.media_item_id')=NEW."MediaItemId"
        AND json_extract(entry.value,'$.code') GLOB '[0-9][0-9][0-9]'
        AND NOT EXISTS (SELECT 1 FROM "JukeboxOnAirRequest" n WHERE n."ChannelId"=NEW."ChannelId"
            AND n."StartMs" >= CAST(unixepoch(NEW."UpdatedAt",'subsec')*1000 AS INTEGER)+27000)
    LIMIT 1;
END;
