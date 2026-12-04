-- One publisher, one offer catalog and one durable check at a time (ADR 0118).
-- UTC epoch seconds let due/lease/backoff comparisons survive process replacement.
ALTER TABLE "OfficialAddonSource" ADD COLUMN "Downloaded" INTEGER NOT NULL DEFAULT 0;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "RefreshPolicyRevision" INTEGER NOT NULL DEFAULT 0;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "ManualPending" INTEGER NOT NULL DEFAULT 0;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "CheckOwner" TEXT NULL;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "CheckManual" INTEGER NOT NULL DEFAULT 0;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "CheckExpires" INTEGER NULL;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "LastAttempt" INTEGER NULL;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "LastSuccess" INTEGER NULL;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "NextDue" INTEGER NULL;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "RetryAt" INTEGER NULL;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "FailureCount" INTEGER NOT NULL DEFAULT 0;
ALTER TABLE "OfficialAddonSource" ADD COLUMN "RefreshError" TEXT NULL;
