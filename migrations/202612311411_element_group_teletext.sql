-- ErsatzRS Atlas extensions. Existing channel instances are independently owned,
-- even when a group later shares the same page. Multiple groups may refer to a
-- single instance but a group uses each template only once per channel.
ALTER TABLE "ChannelTeletextElement" ADD COLUMN "IsGroupOwned" INTEGER NOT NULL DEFAULT 0
    CONSTRAINT "CK_ChannelTeletextElement_IsGroupOwned" CHECK ("IsGroupOwned" IN (0, 1));

CREATE TABLE "ElementGroupTeletextLink" (
    "ElementGroupId" INTEGER NOT NULL,
    "ChannelId" INTEGER NOT NULL,
    "TeletextElementId" INTEGER NOT NULL,
    "ChannelTeletextElementId" INTEGER NOT NULL,
    CONSTRAINT "PK_ElementGroupTeletextLink" PRIMARY KEY ("ElementGroupId", "ChannelId", "TeletextElementId"),
    CONSTRAINT "FK_ElementGroupTeletextLink_ElementGroupChannel_ElementGroupId_ChannelId"
        FOREIGN KEY ("ElementGroupId", "ChannelId") REFERENCES "ElementGroupChannel" ("ElementGroupId", "ChannelId") ON DELETE CASCADE,
    CONSTRAINT "FK_ElementGroupTeletextLink_ElementGroupTeletext_ElementGroupId_TeletextElementId"
        FOREIGN KEY ("ElementGroupId", "TeletextElementId") REFERENCES "ElementGroupTeletext" ("ElementGroupId", "TeletextElementId") ON DELETE CASCADE,
    CONSTRAINT "FK_ElementGroupTeletextLink_ChannelTeletextElement_ChannelTeletextElementId"
        FOREIGN KEY ("ChannelTeletextElementId") REFERENCES "ChannelTeletextElement" ("Id") ON DELETE CASCADE
);
CREATE INDEX "IX_ElementGroupTeletextLink_ChannelTeletextElementId_ElementGroupId"
    ON "ElementGroupTeletextLink" ("ChannelTeletextElementId", "ElementGroupId");
CREATE INDEX "IX_ElementGroupTeletextLink_ElementGroupId_TeletextElementId"
    ON "ElementGroupTeletextLink" ("ElementGroupId", "TeletextElementId");

-- A channel may still need publication after its last group was detached.
-- Compare the pre-edit template IDs, numbers and revisions to detect a full reversal.
CREATE TABLE "ElementGroupTeletextPending" (
    "ChannelId" INTEGER NOT NULL CONSTRAINT "PK_ElementGroupTeletextPending" PRIMARY KEY,
    "BeforePages" TEXT NOT NULL,
    CONSTRAINT "FK_ElementGroupTeletextPending_Channel_ChannelId"
        FOREIGN KEY ("ChannelId") REFERENCES "Channel" ("Id") ON DELETE CASCADE
);
