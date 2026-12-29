-- ErsatzRS-only guide maintenance. Existing review jobs have no measured
-- charge. Store only a bounded counter and two numbers for new refusals.
ALTER TABLE "TeletextGuideRefreshCurrent" ADD COLUMN "ReadLimit" TEXT NULL
    CONSTRAINT "CK_TeletextGuideRefreshCurrent_ReadLimit" CHECK (
        "ReadLimit" IS NULL OR (typeof("ReadLimit") = 'text' AND LENGTH(CAST("ReadLimit" AS BLOB)) <= 128)
    );
