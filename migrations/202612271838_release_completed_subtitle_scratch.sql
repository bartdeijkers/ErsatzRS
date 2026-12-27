-- A completed job can also own released reservations from interrupted attempts
-- or older workers. Never remove a ready file, pin or diagnosed failure.
CREATE TRIGGER IF NOT EXISTS "TR_ItemOperation_ReleaseSubtitleScratch"
AFTER UPDATE OF "State" ON "AddonMediaListItemOperationJob"
WHEN OLD."State" = 1 AND NEW."State" = 2 AND NEW."Kind" = 3
     AND NEW."LeaseOwner" IS NULL AND NEW."LeaseExpiresAt" IS NULL
BEGIN
    DELETE FROM "AddonMediaListArtifact"
    -- A refresh can supersede an in-flight job. Retire that job's scratch
    -- only after a newer job for this exact list item succeeds.
    WHERE "PreparationJobId" IN (
        SELECT "Id" FROM "AddonMediaListItemOperationJob"
        WHERE "AddonMediaListItemId" = NEW."AddonMediaListItemId" AND "Kind" = 3
          AND "AddonMediaListId" = NEW."AddonMediaListId"
          AND "LeaseOwner" IS NULL AND "LeaseExpiresAt" IS NULL
          AND ("Id" = NEW."Id" OR ("Id" < NEW."Id" AND "State" = 5))
    )
      AND "PreparationGeneration" <= (SELECT "Generation" FROM "AddonMediaListItemOperationJob"
                                       WHERE "Id" = "AddonMediaListArtifact"."PreparationJobId")
      AND "AddonMediaListId" = NEW."AddonMediaListId"
      AND "AddonMediaListItemId" = NEW."AddonMediaListItemId"
      AND "Kind" = 0 AND "State" = 3 AND "DiagnosticCode" IS NULL
      AND "CacheKey" = 'subtitle-reservation-' || "PreparationJobId" || '-' ||
          "PreparationGeneration" || '-' || "PreparationLeaseOwner"
      AND "RelativePath" IS NULL AND "ReservedBytes" = 0 AND "ByteLength" IS NULL
      AND "Sha256" IS NULL AND "SubtitleLanguage" IS NULL AND "PreparedSubtitleIdsJson" = '[]'
      AND "CompletedAt" IS NULL AND "LastUsedAt" IS NULL
      AND NOT EXISTS (SELECT 1 FROM "AddonMediaListItemOperationJob" WHERE "ArtifactId" = "AddonMediaListArtifact"."Id")
      AND NOT EXISTS (SELECT 1 FROM "AddonMediaListRevisionItem" WHERE "PreparedArtifactId" = "AddonMediaListArtifact"."Id")
      AND NOT EXISTS (SELECT 1 FROM "AddonMediaListRevisionArtifact" WHERE "AddonMediaListArtifactId" = "AddonMediaListArtifact"."Id");
END;
