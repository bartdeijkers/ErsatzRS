-- Keep ownership independent of the editable element name and add-on updates.
CREATE TABLE "JukeboxTickerGraphic" (
    "AddonId" TEXT NOT NULL CONSTRAINT "PK_JukeboxTickerGraphic" PRIMARY KEY,
    "GraphicsElementId" INTEGER NULL,
    CONSTRAINT "FK_JukeboxTickerGraphic_GraphicsElement" FOREIGN KEY ("GraphicsElementId")
        REFERENCES "GraphicsElement" ("Id") ON DELETE CASCADE
);

CREATE TRIGGER "JukeboxTickerCreateGraphic" AFTER INSERT ON "JukeboxTickerGraphic"
BEGIN
    INSERT INTO "GraphicsElement" ("Kind","Name","ZIndex","Config") VALUES
    (2,'Jukebox ticker',10000,json_object('kind','subtitle','template','[Script Info]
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
'));
    UPDATE "JukeboxTickerGraphic" SET "GraphicsElementId"=last_insert_rowid() WHERE "AddonId"=NEW."AddonId";
END;

CREATE TRIGGER "JukeboxTickerInstall" AFTER INSERT ON "AddonInstallation"
WHEN EXISTS (SELECT 1 FROM json_each(CASE WHEN json_valid(NEW."ManifestJson") THEN NEW."ManifestJson" END,'$.capabilities')
    WHERE CASE WHEN type='object' THEN json_extract(value,'$.id') END = 'jukebox.viewer.v1')
BEGIN
    INSERT INTO "JukeboxTickerGraphic" ("AddonId") VALUES (NEW."AddonId") ON CONFLICT DO NOTHING;
END;

CREATE TRIGGER "JukeboxTickerUpgrade" AFTER UPDATE OF "ManifestJson" ON "AddonInstallation"
WHEN EXISTS (SELECT 1 FROM json_each(CASE WHEN json_valid(NEW."ManifestJson") THEN NEW."ManifestJson" END,'$.capabilities')
    WHERE CASE WHEN type='object' THEN json_extract(value,'$.id') END = 'jukebox.viewer.v1')
BEGIN
    INSERT INTO "JukeboxTickerGraphic" ("AddonId") VALUES (NEW."AddonId") ON CONFLICT DO NOTHING;
END;

INSERT INTO "JukeboxTickerGraphic" ("AddonId")
SELECT a."AddonId" FROM "AddonInstallation" a WHERE EXISTS (
    SELECT 1 FROM json_each(CASE WHEN json_valid(a."ManifestJson") THEN a."ManifestJson" END,'$.capabilities')
    WHERE CASE WHEN type='object' THEN json_extract(value,'$.id') END = 'jukebox.viewer.v1'
);


CREATE VIEW "JukeboxEditionTicker" AS
SELECT e."CollectionId",g."Id",g."ZIndex",json_extract(g."Config",'$.template') AS "Template"
FROM "JukeboxEdition" e JOIN "JukeboxTickerGraphic" t ON t."AddonId"=e."AddonId"
JOIN "GraphicsElement" g ON g."Id"=t."GraphicsElementId" AND g."Kind"=2
WHERE json_extract(g."Config",'$.template') IS NOT NULL;
