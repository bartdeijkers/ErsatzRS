-- Inline each range probe so SQLite can seek into the package index.
-- Start with eligible lists and keep the JSON expression in sync with
-- IX_AddonMediaListDetailJob_ListPackage, including legacy invalid contexts.
WITH Eligible AS NOT MATERIALIZED (
    SELECT "detail"."AddonMediaListItemId", "list"."Id" AS "ListId",
           "detail"."UpdatedAt", "addon"."ContentSha256",
           CAST(CASE WHEN json_valid("detail"."OptionContextJson")
                THEN json_extract("detail"."OptionContextJson", '$.package_content')
           END AS TEXT) AS "Captured"
    FROM "AddonMediaList" AS "list"
    JOIN "AddonInstallation" AS "addon" ON "addon"."AddonId"="list"."AddonId"
    CROSS JOIN "AddonMediaListDetailJob" AS "detail" ON "list"."Id"="detail"."AddonMediaListId"
    JOIN "AddonMediaListItem" AS "item" ON "item"."Id"="detail"."AddonMediaListItemId"
    WHERE "list"."RefreshPublicationPolicy"=2 AND "list"."DetailImportPolicy"=0
      AND "list"."DetailImportAuthorizedAt" IS NOT NULL AND "addon"."Enabled"=1
      AND "list"."ReviewState"<>3 AND "list"."PublicationJournalJson" IS NULL
      AND "item"."Included"=1 AND "item"."Availability"<>1 AND "detail"."State" IN (5,6,7)
      AND NOT EXISTS (SELECT 1 FROM "AddonMediaListPublicationJob" AS "job"
        JOIN "ManagedLibraryOperation" AS "operation" ON "operation"."Id"="job"."OperationId"
        WHERE "job"."AddonMediaListId"="list"."Id" AND "operation"."State" IN (0,1,2))
)
