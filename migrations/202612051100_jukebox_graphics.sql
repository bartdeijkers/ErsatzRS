-- Package roles keep their identity when the operator renames an element.
ALTER TABLE "JukeboxViewerBinding" ADD COLUMN "CatalogueGraphicId" INTEGER
    REFERENCES "GraphicsElement" ("Id") ON DELETE SET NULL;

ALTER TABLE "JukeboxViewerBinding" ADD COLUMN "RequestGraphicId" INTEGER
    REFERENCES "GraphicsElement" ("Id") ON DELETE SET NULL;
ALTER TABLE "JukeboxViewerBinding" ADD COLUMN "ShowRequestQr" INTEGER NOT NULL DEFAULT 0;

CREATE TABLE "JukeboxPackageGraphic" (
    "AddonId" TEXT NOT NULL, "Role" TEXT NOT NULL, "Name" TEXT NOT NULL, "Template" TEXT NOT NULL,
    "GraphicsElementId" INTEGER REFERENCES "GraphicsElement" ("Id") ON DELETE CASCADE,
    CONSTRAINT "PK_JukeboxPackageGraphic" PRIMARY KEY ("AddonId","Role")
);

CREATE TRIGGER "JukeboxPackageCreate" AFTER INSERT ON "JukeboxPackageGraphic"
BEGIN
    INSERT INTO "GraphicsElement" ("Kind","Name","ZIndex","Config")
    VALUES (2,NEW."Name",10000,json_object('kind','subtitle','template',NEW."Template"));
    UPDATE "JukeboxPackageGraphic" SET "GraphicsElementId"=last_insert_rowid()
        WHERE "AddonId"=NEW."AddonId" AND "Role"=NEW."Role";
END;

-- Both install paths adopt the legacy stock template but keep edited sources.
CREATE VIEW "JukeboxGraphicSeed" AS SELECT "AddonId","ManifestJson" FROM "AddonInstallation";
CREATE TRIGGER "JukeboxSeedElements" INSTEAD OF INSERT ON "JukeboxGraphicSeed"
BEGIN
    INSERT INTO "JukeboxTickerGraphic" ("AddonId") VALUES (NEW."AddonId") ON CONFLICT DO NOTHING;
    UPDATE "GraphicsElement" SET "Config"=json_set("Config",'$.template',
        json_extract(NEW."ManifestJson",'$.jukebox_graphics.ticker.template'))
    WHERE "Id"=(SELECT "GraphicsElementId" FROM "JukeboxTickerGraphic" WHERE "AddonId"=NEW."AddonId")
        AND json_type(NEW."ManifestJson",'$.jukebox_graphics.ticker.template')='text'
        AND json_extract("Config",'$.template')='[Script Info]
ScriptType: v4.00+
PlayResX: 1280
PlayResY: 64
WrapStyle: 2
ScaledBorderAndShadow: yes

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Crawl,Roboto,35,&H0000CCFF,&H0000CCFF,&H8000CCFF,&H90000000,0,0,0,0,100,100,0.5,0,1,1.5,0,4,0,0,0,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
{{ JukeboxCrawl }}
';
    INSERT INTO "JukeboxPackageGraphic" ("AddonId","Role","Name","Template")
    SELECT NEW."AddonId",key,value->>'$.name',value->>'$.template'
    FROM json_each(NEW."ManifestJson",'$.jukebox_graphics') WHERE key<>'ticker'
    ON CONFLICT DO NOTHING;
END;

CREATE TRIGGER "JukeboxGraphicsInstall" AFTER INSERT ON "AddonInstallation"
WHEN json_valid(NEW."ManifestJson") AND json_type(NEW."ManifestJson",'$.jukebox_graphics')='object'
BEGIN
    INSERT INTO "JukeboxGraphicSeed" VALUES(NEW."AddonId",NEW."ManifestJson");
END;

CREATE TRIGGER "JukeboxGraphicsUpgrade" AFTER UPDATE OF "ManifestJson" ON "AddonInstallation"
WHEN json_valid(NEW."ManifestJson") AND json_type(NEW."ManifestJson",'$.jukebox_graphics')='object'
BEGIN
    INSERT INTO "JukeboxGraphicSeed" VALUES(NEW."AddonId",NEW."ManifestJson");
END;

CREATE VIEW "JukeboxChannelGraphics" AS
SELECT v.ChannelId,v.CollectionId, COALESCE(g.Id,0) AS Id,COALESCE(g.ZIndex,rge.ZIndex,0) AS ZIndex,COALESCE(g.Config->>'$.template','') AS Template,
       rge.Config->>'$.template' AS RequestTemplate,
       (b.RequestGraphicId IS NOT NULL OR a.ManifestJson->'$.jukebox_graphics' IS NOT NULL) AS Packaged,
       CASE WHEN b.ShowRequestQr THEN qr.GraphicsElementId END AS QrId
FROM PublishedJukeboxViewer v
JOIN JukeboxViewerBinding b ON b.ChannelId=v.ChannelId
JOIN JukeboxEdition e ON e.CollectionId=v.CollectionId
JOIN AddonInstallation a ON a.AddonId=e.AddonId
LEFT JOIN JukeboxTickerGraphic t ON t.AddonId=e.AddonId
LEFT JOIN GraphicsElement g ON g.Id=COALESCE(b.CatalogueGraphicId,t.GraphicsElementId) AND g.Kind=2
LEFT JOIN JukeboxPackageGraphic r ON r.AddonId=e.AddonId AND r.Role='request'
LEFT JOIN GraphicsElement rge ON rge.Id=COALESCE(b.RequestGraphicId,r.GraphicsElementId) AND rge.Kind=2
LEFT JOIN JukeboxPackageGraphic qr ON qr.AddonId=e.AddonId AND qr.Role='qr'
WHERE g.Config->>'$.template' IS NOT NULL OR rge.Id IS NOT NULL OR (b.ShowRequestQr AND qr.GraphicsElementId IS NOT NULL);

ALTER TABLE "JukeboxOnAirRequest" ADD COLUMN "Artist" TEXT NOT NULL DEFAULT '';
ALTER TABLE "JukeboxOnAirRequest" ADD COLUMN "Title" TEXT NOT NULL DEFAULT '';

-- Read the operator's duration at approval. Existing reservations keep their original interval.
CREATE VIEW "JukeboxRequestInterval" AS
WITH sources AS (
    SELECT ChannelId,CollectionId,Packaged,
        substr(RequestTemplate,instr(RequestTemplate,'; JukeboxRequest:')+length('; JukeboxRequest:')) AS tail
    FROM JukeboxChannelGraphics WHERE Packaged=0 OR instr(RequestTemplate,'; JukeboxRequest:')>0
), settings AS (
    SELECT ChannelId,CollectionId,Packaged,trim(substr(tail,1,instr(tail||char(10),char(10))-1)) AS doc FROM sources
)
SELECT ChannelId,CollectionId,CASE WHEN Packaged=0 THEN 5000
    WHEN json_valid(doc) THEN min(30000,max(1000,COALESCE(CAST(doc->>'$.duration_ms' AS INTEGER),5000))) END AS DurationMs
FROM settings;

DROP TRIGGER "JukeboxAnnounceAcceptedRequest";
CREATE TRIGGER "JukeboxAnnounceAcceptedRequest" AFTER UPDATE OF "State" ON "JukeboxRequest"
WHEN OLD."State"='Pending' AND NEW."State"='Accepted'
BEGIN
    DELETE FROM "JukeboxOnAirRequest"
    WHERE "ChannelId"=NEW."ChannelId"
        AND "StartMs" + "DurationMs" <= CAST(unixepoch(NEW."UpdatedAt",'subsec')*1000 AS INTEGER);

    INSERT INTO "JukeboxOnAirRequest"
        ("RequestId", "ChannelId", "CollectionId", "Code", "StartMs", "DurationMs", "Artist", "Title")
    SELECT NEW."Id", NEW."ChannelId", v."CollectionId", json_extract(entry.value,'$.code'),
        timing."StartMs", g.DurationMs, COALESCE(entry.value->>'$.artist',''), COALESCE(entry.value->>'$.title','')
    FROM "PublishedJukeboxViewer" v
    JOIN "JukeboxRequestInterval" g ON g.CollectionId=v.CollectionId AND g.ChannelId=v.ChannelId
    CROSS JOIN json_each(v."Document",'$.entries') entry
    CROSS JOIN (
        SELECT MAX(CAST(unixepoch(NEW."UpdatedAt",'subsec')*1000 AS INTEGER),
            COALESCE(MAX("StartMs" + "DurationMs"), 0)) AS "StartMs"
        FROM "JukeboxOnAirRequest"
        WHERE "ChannelId"=NEW."ChannelId"
    ) timing
    WHERE v."ChannelId"=NEW."ChannelId"
        AND v."CollectionId"=COALESCE(NEW."JukeboxCollectionId",v."DefaultCollectionId")
        AND json_extract(entry.value,'$.media_item_id')=NEW."MediaItemId"
        AND json_extract(entry.value,'$.code') GLOB '[0-9][0-9][0-9]'
        AND timing."StartMs" + g.DurationMs
            <= CAST(unixepoch(NEW."UpdatedAt",'subsec')*1000 AS INTEGER) + 30000
    LIMIT 1;
END;
