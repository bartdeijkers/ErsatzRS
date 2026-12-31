-- Library membership is shared. Only explicit channel links affect output.
CREATE TABLE "ElementGroup" (
    "Id" INTEGER NOT NULL CONSTRAINT "PK_ElementGroup" PRIMARY KEY AUTOINCREMENT,
    "Name" TEXT NOT NULL,
    "NameKey" TEXT NOT NULL,
    "Revision" INTEGER NOT NULL DEFAULT 1,
    CONSTRAINT "CK_ElementGroup_Values" CHECK (length("Name") BETWEEN 1 AND 80 AND length("NameKey") > 0 AND "Revision" > 0)
);
CREATE UNIQUE INDEX "IX_ElementGroup_NameKey" ON "ElementGroup" ("NameKey");

CREATE TABLE "ElementGroupChannel" (
    "ElementGroupId" INTEGER NOT NULL,
    "ChannelId" INTEGER NOT NULL,
    CONSTRAINT "PK_ElementGroupChannel" PRIMARY KEY ("ElementGroupId", "ChannelId"),
    CONSTRAINT "FK_ElementGroupChannel_ElementGroup_ElementGroupId" FOREIGN KEY ("ElementGroupId") REFERENCES "ElementGroup" ("Id") ON DELETE CASCADE,
    CONSTRAINT "FK_ElementGroupChannel_Channel_ChannelId" FOREIGN KEY ("ChannelId") REFERENCES "Channel" ("Id") ON DELETE CASCADE
);
CREATE INDEX "IX_ElementGroupChannel_ChannelId" ON "ElementGroupChannel" ("ChannelId", "ElementGroupId");

-- Library or channel deletion must invalidate an editor opened before the deletion.
CREATE TRIGGER "TR_ElementGroupChannel_Removed" AFTER DELETE ON "ElementGroupChannel"
BEGIN
    UPDATE "ElementGroup" SET "Revision" = "Revision" + 1 WHERE "Id" = OLD."ElementGroupId";
END;

CREATE TABLE "ElementGroupGraphics" (
    "ElementGroupId" INTEGER NOT NULL,
    "GraphicsElementId" INTEGER NOT NULL,
    CONSTRAINT "PK_ElementGroupGraphics" PRIMARY KEY ("ElementGroupId", "GraphicsElementId"),
    CONSTRAINT "FK_ElementGroupGraphics_ElementGroup_ElementGroupId" FOREIGN KEY ("ElementGroupId") REFERENCES "ElementGroup" ("Id") ON DELETE CASCADE,
    CONSTRAINT "FK_ElementGroupGraphics_GraphicsElement_GraphicsElementId" FOREIGN KEY ("GraphicsElementId") REFERENCES "GraphicsElement" ("Id") ON DELETE CASCADE
);
CREATE INDEX "IX_ElementGroupGraphics_GraphicsElementId" ON "ElementGroupGraphics" ("GraphicsElementId", "ElementGroupId");

-- Library or channel deletion must invalidate an editor opened before the deletion.
CREATE TRIGGER "TR_ElementGroupGraphics_Removed" AFTER DELETE ON "ElementGroupGraphics"
BEGIN
    UPDATE "ElementGroup" SET "Revision" = "Revision" + 1 WHERE "Id" = OLD."ElementGroupId";
END;

CREATE TABLE "ElementGroupTeletext" (
    "ElementGroupId" INTEGER NOT NULL,
    "TeletextElementId" INTEGER NOT NULL,
    CONSTRAINT "PK_ElementGroupTeletext" PRIMARY KEY ("ElementGroupId", "TeletextElementId"),
    CONSTRAINT "FK_ElementGroupTeletext_ElementGroup_ElementGroupId" FOREIGN KEY ("ElementGroupId") REFERENCES "ElementGroup" ("Id") ON DELETE CASCADE,
    CONSTRAINT "FK_ElementGroupTeletext_TeletextElement_TeletextElementId" FOREIGN KEY ("TeletextElementId") REFERENCES "TeletextElement" ("Id") ON DELETE CASCADE
);
CREATE INDEX "IX_ElementGroupTeletext_TeletextElementId" ON "ElementGroupTeletext" ("TeletextElementId", "ElementGroupId");

-- Library or channel deletion must invalidate an editor opened before the deletion.
CREATE TRIGGER "TR_ElementGroupTeletext_Removed" AFTER DELETE ON "ElementGroupTeletext"
BEGIN
    UPDATE "ElementGroup" SET "Revision" = "Revision" + 1 WHERE "Id" = OLD."ElementGroupId";
END;
