CREATE TABLE "SmartShufflePreset" (
    "Id" INTEGER NOT NULL CONSTRAINT "PK_SmartShufflePreset" PRIMARY KEY AUTOINCREMENT,
    "Name" TEXT NOT NULL COLLATE NOCASE CHECK(length(trim("Name")) BETWEEN 1 AND 100),
    "Policy" TEXT NOT NULL CHECK(json_valid("Policy")),
    "Revision" INTEGER NOT NULL DEFAULT 1
);
CREATE UNIQUE INDEX "IX_SmartShufflePreset_Name" ON "SmartShufflePreset" ("Name");
ALTER TABLE "BlockItem" ADD COLUMN "SmartShufflePresetId" INTEGER NULL
    CONSTRAINT "FK_BlockItem_SmartShufflePreset" REFERENCES "SmartShufflePreset" ("Id") ON DELETE RESTRICT;
CREATE INDEX "IX_BlockItem_SmartShufflePresetId" ON "BlockItem" ("SmartShufflePresetId") WHERE "SmartShufflePresetId" IS NOT NULL;
