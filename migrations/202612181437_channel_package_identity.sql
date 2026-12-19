-- ADR 0152. Channel packages are an ErsatzRS extension. Keep the approved
-- archive separate from the editable channel and its editable graphics.
CREATE TABLE "ChannelPackage" (
    "PackageId" TEXT NOT NULL CONSTRAINT "PK_ChannelPackage" PRIMARY KEY,
    "ChannelId" INTEGER NOT NULL,
    "Sha256" TEXT NOT NULL,
    "Archive" BLOB NOT NULL,
    "LogoFile" TEXT NOT NULL,
    "ImportedAt" TEXT NOT NULL,
    CONSTRAINT "FK_ChannelPackage_Channel_ChannelId" FOREIGN KEY ("ChannelId") REFERENCES "Channel" ("Id") ON DELETE CASCADE
);
CREATE UNIQUE INDEX "IX_ChannelPackage_ChannelId" ON "ChannelPackage" ("ChannelId");
CREATE UNIQUE INDEX "IX_ChannelPackage_LogoFile" ON "ChannelPackage" ("LogoFile");

CREATE TABLE "ChannelPackageGraphic" (
    "PackageId" TEXT NOT NULL,
    "GraphicId" TEXT NOT NULL,
    "GraphicsElementId" INTEGER NULL,
    "ImageFile" TEXT NOT NULL,
    CONSTRAINT "PK_ChannelPackageGraphic" PRIMARY KEY ("PackageId", "GraphicId"),
    CONSTRAINT "FK_ChannelPackageGraphic_ChannelPackage_PackageId" FOREIGN KEY ("PackageId") REFERENCES "ChannelPackage" ("PackageId") ON DELETE CASCADE,
    CONSTRAINT "FK_ChannelPackageGraphic_GraphicsElement_GraphicsElementId" FOREIGN KEY ("GraphicsElementId") REFERENCES "GraphicsElement" ("Id") ON DELETE SET NULL
);
CREATE UNIQUE INDEX "IX_ChannelPackageGraphic_GraphicsElementId" ON "ChannelPackageGraphic" ("GraphicsElementId");
CREATE UNIQUE INDEX "IX_ChannelPackageGraphic_ImageFile" ON "ChannelPackageGraphic" ("ImageFile");

-- Commit host-generated filenames before creating files. Remove reservations
-- in the same transaction that publishes the channel and asset ownership.
CREATE TABLE "ChannelPackagePending" (
    "FileName" TEXT NOT NULL CONSTRAINT "PK_ChannelPackagePending" PRIMARY KEY,
    "ImportId" TEXT NOT NULL,
    "IsLogo" INTEGER NOT NULL
);
CREATE INDEX "IX_ChannelPackagePending_ImportId" ON "ChannelPackagePending" ("ImportId");
