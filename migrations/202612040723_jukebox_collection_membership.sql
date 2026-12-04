-- An operator can prepare a repertoire before publishing its first edition.
ALTER TABLE "Collection" ADD COLUMN "IsJukebox" INTEGER NOT NULL DEFAULT 0
    CHECK ("IsJukebox" IN (0, 1));
UPDATE "Collection" SET "IsJukebox" = 1
WHERE "Id" IN (SELECT "CollectionId" FROM "JukeboxEdition");
