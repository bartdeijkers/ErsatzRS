-- ADR 0146: the channel's public request page may use a stylesheet declared by an add-on.
-- NULL keeps the host's built-in request-page design.
ALTER TABLE "JukeboxViewerBinding" ADD COLUMN "RequestThemeAddonId" TEXT NULL;
ALTER TABLE "JukeboxViewerBinding" ADD COLUMN "RequestThemeKey" TEXT NULL;
