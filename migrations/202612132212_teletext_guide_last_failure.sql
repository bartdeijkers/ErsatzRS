-- ErsatzRS guide diagnostics. The original stale ceiling is independent of
-- the last failed attempt. Legacy rows have no reliable last-attempt time.
ALTER TABLE "TeletextGuideRefreshCurrent" ADD COLUMN "LastFailureAt" TEXT NULL;
