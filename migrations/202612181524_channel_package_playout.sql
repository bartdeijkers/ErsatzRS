-- ADR 0152. Track the exact initial Classic inputs across a worker restart.
-- Deleted or replaced operator objects invalidate a pending import. Keep the
-- ownership row so the worker never silently recreates those objects.
CREATE TABLE "ChannelPackagePlayout" (
    "ChannelId" INTEGER NOT NULL CONSTRAINT "PK_ChannelPackagePlayout" PRIMARY KEY,
    "PlayoutId" INTEGER NULL,
    "ProgramScheduleId" INTEGER NULL,
    "PlaylistId" INTEGER NULL,
    "OrderedMedia" TEXT NOT NULL,
    "Activated" INTEGER NOT NULL DEFAULT 0,
    CONSTRAINT "FK_ChannelPackagePlayout_ChannelPackage_ChannelId" FOREIGN KEY ("ChannelId") REFERENCES "ChannelPackage" ("ChannelId") ON DELETE CASCADE,
    CONSTRAINT "FK_ChannelPackagePlayout_Playout_PlayoutId" FOREIGN KEY ("PlayoutId") REFERENCES "Playout" ("Id") ON DELETE SET NULL,
    CONSTRAINT "FK_ChannelPackagePlayout_ProgramSchedule_ProgramScheduleId" FOREIGN KEY ("ProgramScheduleId") REFERENCES "ProgramSchedule" ("Id") ON DELETE SET NULL,
    CONSTRAINT "FK_ChannelPackagePlayout_Playlist_PlaylistId" FOREIGN KEY ("PlaylistId") REFERENCES "Playlist" ("Id") ON DELETE SET NULL
);
CREATE UNIQUE INDEX "IX_ChannelPackagePlayout_PlayoutId" ON "ChannelPackagePlayout" ("PlayoutId");
CREATE UNIQUE INDEX "IX_ChannelPackagePlayout_ProgramScheduleId" ON "ChannelPackagePlayout" ("ProgramScheduleId");
CREATE UNIQUE INDEX "IX_ChannelPackagePlayout_PlaylistId" ON "ChannelPackagePlayout" ("PlaylistId");
