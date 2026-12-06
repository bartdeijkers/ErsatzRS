-- ErsatzRS jukebox announcements retain the duration assigned at approval.
-- Leave previously scheduled notices at three seconds so upgrades cannot replay them.
ALTER TABLE "JukeboxOnAirRequest" ADD COLUMN "DurationMs" INTEGER NOT NULL DEFAULT 3000
    CHECK ("DurationMs" > 0);

DROP TRIGGER "JukeboxAnnounceAcceptedRequest";
CREATE TRIGGER "JukeboxAnnounceAcceptedRequest" AFTER UPDATE OF "State" ON "JukeboxRequest"
WHEN OLD."State"='Pending' AND NEW."State"='Accepted'
BEGIN
    DELETE FROM "JukeboxOnAirRequest"
    WHERE "ChannelId"=NEW."ChannelId"
        AND "StartMs" + "DurationMs" <= CAST(unixepoch(NEW."UpdatedAt",'subsec')*1000 AS INTEGER);

    INSERT INTO "JukeboxOnAirRequest"
        ("RequestId", "ChannelId", "CollectionId", "Code", "StartMs", "DurationMs")
    SELECT NEW."Id", NEW."ChannelId", v."CollectionId", json_extract(entry.value,'$.code'),
        timing."StartMs", timing."DurationMs"
    FROM "PublishedJukeboxViewer" v
    JOIN "JukeboxEditionTicker" g ON g."CollectionId"=v."CollectionId"
    CROSS JOIN json_each(v."Document",'$.entries') entry
    CROSS JOIN (
        SELECT MAX(CAST(unixepoch(NEW."UpdatedAt",'subsec')*1000 AS INTEGER),
            COALESCE(MAX("StartMs" + "DurationMs"), 0)) AS "StartMs",
            5000 AS "DurationMs"
        FROM "JukeboxOnAirRequest"
        WHERE "ChannelId"=NEW."ChannelId"
    ) timing
    WHERE v."ChannelId"=NEW."ChannelId"
        AND v."CollectionId"=COALESCE(NEW."JukeboxCollectionId",v."DefaultCollectionId")
        AND json_extract(entry.value,'$.media_item_id')=NEW."MediaItemId"
        AND json_extract(entry.value,'$.code') GLOB '[0-9][0-9][0-9]'
        AND timing."StartMs" + timing."DurationMs"
            <= CAST(unixepoch(NEW."UpdatedAt",'subsec')*1000 AS INTEGER) + 30000
    LIMIT 1;
END;
