-- ErsatzRS used Failed for released scratch space, even after successful
-- subtitle operations. Keep diagnostics, live attempts and all file pins.
DELETE FROM "AddonMediaListArtifact" AS "a"
WHERE "a"."Kind" = 0 AND "a"."State" = 3
  AND "a"."CacheKey" = 'subtitle-reservation-' || "a"."PreparationJobId" || '-' ||
      "a"."PreparationGeneration" || '-' || "a"."PreparationLeaseOwner"
  AND "a"."ReservedBytes" = 0 AND "a"."DiagnosticCode" IS NULL
  AND "a"."RelativePath" IS NULL AND "a"."ByteLength" IS NULL AND "a"."Sha256" IS NULL
  AND "a"."SubtitleLanguage" IS NULL AND "a"."PreparedSubtitleIdsJson" = '[]'
  AND "a"."CompletedAt" IS NULL AND "a"."LastUsedAt" IS NULL
  AND "a"."Id" NOT IN (SELECT "ArtifactId" FROM "AddonMediaListItemOperationJob" WHERE "ArtifactId" IS NOT NULL)
  AND "a"."Id" NOT IN (SELECT "PreparedArtifactId" FROM "AddonMediaListRevisionItem" WHERE "PreparedArtifactId" IS NOT NULL)
  AND NOT EXISTS (SELECT 1 FROM "AddonMediaListRevisionArtifact" WHERE "AddonMediaListArtifactId" = "a"."Id")
  AND EXISTS (
      SELECT 1 FROM "AddonMediaListItemOperationJob" AS "j"
      WHERE "j"."Id" = "a"."PreparationJobId" AND "j"."Kind" = 3
        AND "j"."AddonMediaListId" = "a"."AddonMediaListId"
        AND "j"."AddonMediaListItemId" = "a"."AddonMediaListItemId"
        AND "j"."Generation" >= "a"."PreparationGeneration"
        AND "j"."LeaseOwner" IS NULL AND "j"."LeaseExpiresAt" IS NULL
        AND ("j"."State" = 2 OR ("j"."State" = 5 AND EXISTS (
            SELECT 1 FROM "AddonMediaListItemOperationJob" AS "successor"
            WHERE "successor"."AddonMediaListItemId" = "j"."AddonMediaListItemId"
              AND "successor"."AddonMediaListId" = "j"."AddonMediaListId"
              AND "successor"."Kind" = 3 AND "successor"."State" = 2
              AND "successor"."Id" > "j"."Id"
        )))
  );
