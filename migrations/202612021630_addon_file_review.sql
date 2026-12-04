-- Profile-local, time-limited review slots. Reserving size before extraction
-- bounds concurrency and retained bytes. Successful publication consumes the
-- immutable upload in the same writer transaction as the install/source edit.
CREATE TABLE "AddonFileReview" (
    "Token" TEXT NOT NULL CONSTRAINT "PK_AddonFileReview" PRIMARY KEY,
    "Expires" INTEGER NOT NULL,
    "Size" INTEGER NOT NULL CHECK ("Size" > 0),
    "Review" TEXT,
    "Sha256" TEXT,
    "PreviousState" TEXT,
    "RepositoryId" TEXT,
    "Claim" TEXT,
    "ClaimExpires" INTEGER
);


-- Deletion is an ownership boundary even when a later import recreates the
-- exact original path, contents and initial StateRevision. At most four
-- review slots exist; invalidating only matching reviews also preserves an
-- explicit removal made after a review that initially observed no source.
CREATE TRIGGER "TR_AddonFileReview_SourceRemoved" AFTER DELETE ON "AddonSource"
BEGIN
    UPDATE "AddonFileReview" SET "PreviousState" = 'source-removed'
    WHERE "RepositoryId" = OLD."Id" AND "Expires" > 0;
END;
