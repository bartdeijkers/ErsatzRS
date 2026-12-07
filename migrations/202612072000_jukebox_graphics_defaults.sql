-- Jukebox package graphics follow package updates until the operator edits
-- them, and the request QR becomes an ordinary decoration graphic.

-- Last package template applied to the ticker, to tell stock from edited.
ALTER TABLE "JukeboxTickerGraphic" ADD COLUMN "Template" TEXT NULL;

UPDATE "JukeboxTickerGraphic" SET "Template"=(
    SELECT a."ManifestJson"->>'$.jukebox_graphics.ticker.template'
    FROM "AddonInstallation" a JOIN "GraphicsElement" g ON g."Id"="JukeboxTickerGraphic"."GraphicsElementId"
    WHERE a."AddonId"="JukeboxTickerGraphic"."AddonId" AND json_valid(a."ManifestJson")
        AND json_type(a."ManifestJson",'$.jukebox_graphics.ticker.template')='text'
        AND rtrim(replace(g."Config"->>'$.template',char(13),''),char(10)||char(32))=rtrim(replace(a."ManifestJson"->>'$.jukebox_graphics.ticker.template',char(13),''),char(10)||char(32))
);

-- A package update replaces a graphic whose template still equals the one the
-- package supplied last (ignoring line endings and trailing blank lines).
-- Edited graphics, renamed or not, keep their source.
DROP TRIGGER "JukeboxSeedElements";
CREATE TRIGGER "JukeboxSeedElements" INSTEAD OF INSERT ON "JukeboxGraphicSeed"
BEGIN
    INSERT INTO "JukeboxTickerGraphic" ("AddonId") VALUES (NEW."AddonId") ON CONFLICT DO NOTHING;
    UPDATE "GraphicsElement" SET "Config"=json_set("Config",'$.template',
        NEW."ManifestJson"->>'$.jukebox_graphics.ticker.template')
    WHERE "Id"=(SELECT "GraphicsElementId" FROM "JukeboxTickerGraphic" WHERE "AddonId"=NEW."AddonId")
        AND json_type(NEW."ManifestJson",'$.jukebox_graphics.ticker.template')='text'
        AND (rtrim(replace("Config"->>'$.template',char(13),''),char(10)||char(32))=rtrim(replace('[Script Info]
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
',char(13),''),char(10)||char(32))
            OR rtrim(replace("Config"->>'$.template',char(13),''),char(10)||char(32))=(SELECT rtrim(replace("Template",char(13),''),char(10)||char(32)) FROM "JukeboxTickerGraphic" WHERE "AddonId"=NEW."AddonId"));
    UPDATE "JukeboxTickerGraphic" SET "Template"=NEW."ManifestJson"->>'$.jukebox_graphics.ticker.template'
    WHERE "AddonId"=NEW."AddonId" AND json_type(NEW."ManifestJson",'$.jukebox_graphics.ticker.template')='text';

    INSERT INTO "JukeboxPackageGraphic" ("AddonId","Role","Name","Template")
    SELECT NEW."AddonId",key,value->>'$.name',value->>'$.template'
    FROM json_each(NEW."ManifestJson",'$.jukebox_graphics') WHERE key<>'ticker'
    ON CONFLICT DO NOTHING;
    UPDATE "GraphicsElement" SET "Config"=json_set("Config",'$.template',(
        SELECT j.value->>'$.template' FROM "JukeboxPackageGraphic" r
        JOIN json_each(NEW."ManifestJson",'$.jukebox_graphics') j ON j.key=r."Role"
        WHERE r."AddonId"=NEW."AddonId" AND r."GraphicsElementId"="GraphicsElement"."Id"))
    WHERE "Id" IN (
        SELECT r."GraphicsElementId" FROM "JukeboxPackageGraphic" r
        JOIN json_each(NEW."ManifestJson",'$.jukebox_graphics') j ON j.key=r."Role"
        JOIN "GraphicsElement" g ON g."Id"=r."GraphicsElementId"
        WHERE r."AddonId"=NEW."AddonId" AND j.key<>'ticker'
            AND json_type(j.value,'$.template')='text'
            AND rtrim(replace(g."Config"->>'$.template',char(13),''),char(10)||char(32))=rtrim(replace(r."Template",char(13),''),char(10)||char(32)));
    UPDATE "JukeboxPackageGraphic" SET "Template"=(
        SELECT value->>'$.template' FROM json_each(NEW."ManifestJson",'$.jukebox_graphics') WHERE key="Role")
    WHERE "AddonId"=NEW."AddonId" AND "Role" IN (
        SELECT key FROM json_each(NEW."ManifestJson",'$.jukebox_graphics')
        WHERE key<>'ticker' AND json_type(value,'$.template')='text');
END;

-- Move the standalone "Show request QR code" option to the playout's
-- decoration. A channel keeps the legacy flag only when its decoration cannot
-- take the QR without changing other channels or hidden graphics.
CREATE TEMP TABLE "JukeboxQrMove" AS
SELECT b."ChannelId", p."Id" AS "PlayoutId", p."DecoId",
    (SELECT r."GraphicsElementId" FROM "JukeboxEdition" e
        JOIN "JukeboxPackageGraphic" r ON r."AddonId"=e."AddonId" AND r."Role"='qr'
        WHERE e."CollectionId"=b."CollectionId" AND r."GraphicsElementId" IS NOT NULL LIMIT 1) AS "QrId",
    NULL AS "Action"
FROM "JukeboxViewerBinding" b JOIN "Playout" p ON p."ChannelId"=b."ChannelId"
WHERE b."ShowRequestQr";

UPDATE temp."JukeboxQrMove" SET "Action"=CASE
    WHEN "QrId" IS NULL THEN 'none'
    WHEN "DecoId" IS NULL THEN 'create'
    WHEN EXISTS (SELECT 1 FROM "Deco" d JOIN "DecoGraphicsElement" dg ON dg."DecoId"=d."Id"
        JOIN "GraphicsElement" g ON g."Id"=dg."GraphicsElementId"
        WHERE d."Id"=temp."JukeboxQrMove"."DecoId" AND d."GraphicsElementsMode" IN (2,3)
            AND (g."Config"->>'$.image' LIKE 'qr:%' OR instr(g."Config"->>'$.template','JukeboxQr')>0)) THEN 'present'
    WHEN (SELECT COUNT(*) FROM "Playout" o WHERE o."DecoId"=temp."JukeboxQrMove"."DecoId")=1
        AND EXISTS (SELECT 1 FROM "Deco" d WHERE d."Id"=temp."JukeboxQrMove"."DecoId" AND (d."GraphicsElementsMode" IN (2,3)
            OR (d."GraphicsElementsMode"=0 AND NOT EXISTS (SELECT 1 FROM "DecoGraphicsElement" dg WHERE dg."DecoId"=d."Id"))))
        THEN 'attach'
    ELSE 'keep' END;

INSERT INTO "DecoGroup" ("Name")
SELECT 'Jukebox request QR' WHERE EXISTS (SELECT 1 FROM temp."JukeboxQrMove" WHERE "Action"='create')
    AND NOT EXISTS (SELECT 1 FROM "DecoGroup" WHERE "Name"='Jukebox request QR');

INSERT INTO "Deco" ("DecoGroupId","Name","BreakContentMode","DefaultFillerMode","DefaultFillerCollectionType",
    "DefaultFillerTrimToFit","DeadAirFallbackMode","DeadAirFallbackCollectionType","GraphicsElementsMode",
    "UseGraphicsElementsDuringFiller","UseWatermarkDuringFiller","WatermarkMode")
SELECT (SELECT "Id" FROM "DecoGroup" WHERE "Name"='Jukebox request QR'),
    'Request QR · playout '||"PlayoutId",0,0,0,0,0,0,3,1,0,0
FROM temp."JukeboxQrMove" WHERE "Action"='create';

UPDATE "Playout" SET "DecoId"=(SELECT d."Id" FROM "Deco" d JOIN "DecoGroup" dg ON dg."Id"=d."DecoGroupId"
    WHERE dg."Name"='Jukebox request QR' AND d."Name"='Request QR · playout '||"Playout"."Id")
WHERE "Id" IN (SELECT "PlayoutId" FROM temp."JukeboxQrMove" WHERE "Action"='create');
UPDATE temp."JukeboxQrMove" SET "DecoId"=(SELECT "DecoId" FROM "Playout" WHERE "Id"="PlayoutId"),"Action"='attach'
WHERE "Action"='create';

UPDATE "Deco" SET "GraphicsElementsMode"=3
WHERE "GraphicsElementsMode"=0 AND "Id" IN (SELECT "DecoId" FROM temp."JukeboxQrMove" WHERE "Action"='attach');
INSERT INTO "DecoGraphicsElement" ("DecoId","GraphicsElementId")
SELECT "DecoId","QrId" FROM temp."JukeboxQrMove" WHERE "Action"='attach'
ON CONFLICT DO NOTHING;

UPDATE "JukeboxViewerBinding" SET "ShowRequestQr"=0
WHERE "ShowRequestQr" AND NOT EXISTS (
    SELECT 1 FROM temp."JukeboxQrMove" m WHERE m."ChannelId"="JukeboxViewerBinding"."ChannelId" AND m."Action"='keep');

DROP TABLE temp."JukeboxQrMove";
