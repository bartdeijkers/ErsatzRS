-- A physical playout item owns one claim and can fulfil several viewer receipts.
DROP INDEX "IX_JukeboxRequest_ChannelId_MediaItemId_Active";
CREATE UNIQUE INDEX "IX_JukeboxRequest_ActiveVote"
    ON "JukeboxRequest" ("ChannelId","MediaItemId","SourceId","RequesterId")
    WHERE "State" IN ('Pending','Accepted','Queued','Playing');
DROP INDEX "IX_JukeboxRequest_PlayoutItemId";
CREATE INDEX "IX_JukeboxRequest_PlayoutItemId" ON "JukeboxRequest" ("PlayoutItemId")
    WHERE "PlayoutItemId" IS NOT NULL;

CREATE VIEW "JukeboxActiveReservation" AS
SELECT r.* FROM "JukeboxRequest" r JOIN "PlayoutItem" p
    ON p."Id"=r."PlayoutItemId" AND p."JukeboxRequestId"=r."Id"
WHERE r."State" IN ('Queued','Playing');

CREATE TRIGGER "JukeboxQueueVotes" AFTER UPDATE OF "PlayoutItemId" ON "JukeboxRequest"
WHEN NEW."State"='Queued' AND EXISTS (SELECT 1 FROM "JukeboxActiveReservation" WHERE "Id"=NEW."Id")
BEGIN
    UPDATE "JukeboxRequest" SET "State"='Queued',"RetryAfter"=NULL,
        "PlayoutItemId"=NEW."PlayoutItemId","ScheduledStart"=NEW."ScheduledStart",
        "ScheduledFinish"=NEW."ScheduledFinish","UpdatedAt"=NEW."UpdatedAt"
    WHERE "ChannelId"=NEW."ChannelId" AND "MediaItemId"=NEW."MediaItemId"
        AND "State"='Accepted' AND julianday("ExpiresAt")>julianday(NEW."ScheduledStart");
END;

-- Moderation controls which votes can initiate playback. A confirmed broadcast
-- also fulfils outstanding votes submitted before that occurrence finished.
CREATE TRIGGER "JukeboxFinishOutstandingVotes" AFTER UPDATE OF "State" ON "JukeboxRequest"
WHEN NEW."State"='Played' AND OLD."State"='Playing' AND NEW."PlayoutItemId" IS NOT NULL
BEGIN
    UPDATE "JukeboxRequest" SET "State"='Played',"Reason"=NULL,
        "PlayoutItemId"=NEW."PlayoutItemId","ScheduledStart"=NEW."ScheduledStart",
        "ScheduledFinish"=NEW."ScheduledFinish","UpdatedAt"=NEW."UpdatedAt"
    WHERE "ChannelId"=NEW."ChannelId" AND "MediaItemId"=NEW."MediaItemId"
        AND "State" IN ('Pending','Accepted')
        AND julianday("CreatedAt")<julianday(NEW."ScheduledFinish")
        AND julianday("ExpiresAt")>julianday(NEW."UpdatedAt");
END;
