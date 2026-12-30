-- Store only completed detail contexts and compare as text, matching
-- AddonInstallation.ContentSha256. Missing or malformed contexts yield NULL.
CREATE INDEX "IX_AddonMediaListDetailJob_ListPackage" ON "AddonMediaListDetailJob" (
    "AddonMediaListId",
    CAST(CASE WHEN json_valid("OptionContextJson")
         THEN json_extract("OptionContextJson", '$.package_content')
    END AS TEXT)
) WHERE "State" IN (5,6,7);
