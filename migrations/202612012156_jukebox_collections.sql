-- ADR 0142. Editions outlive channel assignments. The ordinary collection owns membership.
CREATE TABLE "JukeboxEdition" (
    "CollectionId" INTEGER NOT NULL CONSTRAINT "PK_JukeboxEdition" PRIMARY KEY,
    "AddonId" TEXT NOT NULL,
    "ContentSha256" TEXT NOT NULL,
    "Generation" TEXT NOT NULL,
    "Document" TEXT NOT NULL,
    CONSTRAINT "FK_JukeboxEdition_Collection" FOREIGN KEY ("CollectionId") REFERENCES "Collection" ("Id") ON DELETE CASCADE
);

-- An intentional reservation may include occupied and empty selection positions.
CREATE TABLE "JukeboxCodeIsland" (
    "CollectionId" INTEGER NOT NULL,
    "FirstCode" INTEGER NOT NULL CHECK ("FirstCode" BETWEEN 1 AND 999),
    "LastCode" INTEGER NOT NULL CHECK ("LastCode" BETWEEN "FirstCode" AND 999),
    "Name" TEXT NOT NULL,
    CONSTRAINT "PK_JukeboxCodeIsland" PRIMARY KEY ("CollectionId","FirstCode"),
    CONSTRAINT "FK_JukeboxCodeIsland_Edition" FOREIGN KEY ("CollectionId") REFERENCES "JukeboxEdition" ("CollectionId") ON DELETE CASCADE
);

-- Retain the original collection identity even if the collection is removed.
ALTER TABLE "JukeboxRequest" ADD COLUMN "JukeboxCollectionId" INTEGER NULL;

CREATE TABLE "JukeboxViewerBinding" (
    "ChannelId" INTEGER NOT NULL CONSTRAINT "PK_JukeboxViewerBinding" PRIMARY KEY,
    "CollectionId" INTEGER NOT NULL,
    "AutomaticApproval" INTEGER NOT NULL,
    CONSTRAINT "FK_JukeboxViewerBinding_JukeboxChannel" FOREIGN KEY ("ChannelId") REFERENCES "JukeboxChannel" ("ChannelId") ON DELETE CASCADE,
    CONSTRAINT "FK_JukeboxViewerBinding_JukeboxEdition" FOREIGN KEY ("CollectionId") REFERENCES "JukeboxEdition" ("CollectionId") ON DELETE CASCADE
);
CREATE INDEX "IX_JukeboxViewerBinding_CollectionId" ON "JukeboxViewerBinding" ("CollectionId");

-- Keep the existing channel catalogue contract while allowing an editor to
-- publish the same repertoire before choosing its first channel.
DROP VIEW "JukeboxCatalog";
CREATE VIEW "JukeboxCollectionCatalog" AS
SELECT ci."CollectionId", v."Id" AS "MediaItemId", v."ArtistId",
       COALESCE(NULLIF(m."Title", ''), CAST(v."Id" AS TEXT)) AS "Title",
       COALESCE((SELECT am."Title" FROM "ArtistMetadata" am WHERE am."ArtistId"=v."ArtistId"
                 ORDER BY am."Id" LIMIT 1), '') AS "Artist",
       version."Duration"
FROM (SELECT DISTINCT "CollectionId","MediaItemId" FROM "CollectionItem") ci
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

CREATE VIEW "JukeboxCatalog" AS
SELECT c."ChannelId", v."MediaItemId", v."ArtistId", v."Title", v."Artist", v."Duration"
FROM "JukeboxChannel" c JOIN "JukeboxCollectionCatalog" v ON v."CollectionId" = c."CollectionId";

-- An adapter request without an edition retains the legacy channel default.
CREATE VIEW "JukeboxRequestCatalog" AS
SELECT r."Id" AS "RequestId", v."CollectionId", v."MediaItemId", v."Duration"
FROM "JukeboxRequest" r JOIN "JukeboxChannel" c ON c."ChannelId"=r."ChannelId"
JOIN "JukeboxCollectionCatalog" v ON v."CollectionId"=COALESCE(r."JukeboxCollectionId",c."CollectionId")
    AND v."MediaItemId"=r."MediaItemId";

CREATE VIEW "PublishedJukeboxViewer" AS
SELECT b."ChannelId", b."CollectionId" AS "DefaultCollectionId", e."CollectionId",
       b."AutomaticApproval", e."Generation", e."Document"
FROM "JukeboxViewerBinding" b
JOIN "Channel" ch ON ch."Id"=b."ChannelId" AND ch."IsEnabled"=1
JOIN "FFmpegProfile" f ON f."Id"=ch."FFmpegProfileId" AND f."TranscodeVideo"<>0 AND f."VideoFormat"<>99
JOIN "JukeboxChannel" c ON c."ChannelId"=b."ChannelId" AND c."CollectionId"=b."CollectionId"
CROSS JOIN "JukeboxEdition" e
JOIN "AddonInstallation" a ON a."AddonId"=e."AddonId" AND a."Enabled"=1 AND a."ContentSha256"=e."ContentSha256";

-- Reconfiguring the independent adapter API unlinks the old viewer edition.
CREATE TRIGGER "JukeboxCollectionRebound" AFTER UPDATE OF "CollectionId" ON "JukeboxChannel"
WHEN NEW."CollectionId" <> OLD."CollectionId"
BEGIN
    DELETE FROM "JukeboxViewerBinding" WHERE "ChannelId"=NEW."ChannelId";
END;
