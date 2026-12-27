-- The foreign key check for each released reservation otherwise scans every
-- historical operation, including the much larger set without any artifact.
CREATE INDEX IF NOT EXISTS "IX_AddonMediaListItemOperationJob_ArtifactId"
    ON "AddonMediaListItemOperationJob" ("ArtifactId") WHERE "ArtifactId" IS NOT NULL;
