-- ADR 0151. Reindex immutable ErsatzRS option declarations without changing
-- the row IDs referenced by saved drafts and published revisions.
CREATE UNIQUE INDEX "IX_AddonMediaListOptionSchema_AddonId_CapabilityId_SchemaDigest"
    ON "AddonMediaListOptionSchema" ("AddonId", "CapabilityId", "SchemaDigest");
DROP INDEX "IX_AddonMediaListOptionSchema_AddonId_CapabilityId";
