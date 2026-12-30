import { expect, Page, TestInfo, test } from '@playwright/test';
import { createHash } from 'crypto';
import { createServer } from 'node:http';
import { execFileSync } from 'child_process';
import { chmodSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'fs';
import { dirname, join, relative } from 'path';

const dbPath = process.env.E2E_DB_PATH ?? process.env.ERSATZRS_DB_PATH;

type ProviderSeed = {
  plexSourceId: number;
  plexLibraryId: number;
  jellyfinSourceId: number;
  jellyfinLibraryId: number;
  embySourceId: number;
  embyLibraryId: number;
};

type MediaSeed = {
  collectionId: number;
  collectionName: string;
  normalMovieId: number;
  normalMovieTitle: string;
  trashMovieId: number;
  trashMovieTitle: string;
};

type AddonListSeed = {
  editorListId: number;
  editorListName: string;
  addonId: string;
  editorProviderId: string;
  editorSourceUrl: string;
  deleteListId: number;
  deleteListName: string;
  editorItemId: number;
  replacementMediaItemId: number;
  replacementMediaVersionId: number;
  replacementMediaStreamId: number;
  replacementTitle: string;
  importProviderId: string;
  importListName: string;
  importSourceUrl: string;
  recoveryFlagPath: string;
};

function projectBase(testInfo: TestInfo): number {
  const projectOffset = Array.from(testInfo.project.name).reduce(
    (total, char) => total + char.charCodeAt(0),
    0,
  ) * 1_000;
  return 250_000 + projectOffset;
}

function sqlEscape(value: string): string {
  return value.replace(/'/g, "''");
}

function sqlite(sql: string): string {
  if (!dbPath) {
    throw new Error('E2E_DB_PATH or ERSATZRS_DB_PATH is required for hydration route seeding');
  }
  return execFileSync('sqlite3', [dbPath], {
    input: `.timeout 10000\n${sql}`,
    encoding: 'utf8',
  }).trim();
}

function addonContentHash(root: string): string {
  const files: string[] = [];
  const visit = (directory: string): void => {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const path = join(directory, entry.name);
      if (entry.isDirectory()) {
        visit(path);
      } else if (entry.isFile()) {
        files.push(path);
      } else {
        throw new Error(`Unsupported add-on fixture entry: ${path}`);
      }
    }
  };
  visit(root);
  files.sort();

  const hash = createHash('sha256');
  hash.update(Buffer.from('ersatzrs-addon-content-v1\0'));
  for (const path of files) {
    const encodedPath = Buffer.from(relative(root, path).split('\\').join('/'));
    const pathLength = Buffer.alloc(8);
    pathLength.writeBigUInt64LE(BigInt(encodedPath.length));
    const contents = readFileSync(path);
    const fileLength = Buffer.alloc(8);
    fileLength.writeBigUInt64LE(BigInt(contents.length));
    hash.update(pathLength);
    hash.update(encodedPath);
    hash.update(fileLength);
    hash.update(contents);
    hash.update(Buffer.from([0]));
  }
  return hash.digest('hex');
}

function isBenignAbortError(text: string): boolean {
  return (
    (text.includes('AbortError') && text.toLowerCase().includes('operation was aborted')) ||
    text.includes('NetworkError when attempting to fetch resource')
  );
}

function watchRuntimeErrors(page: Page): string[] {
  const runtimeErrors: string[] = [];
  page.on('pageerror', (error) => {
    const text = error.stack ?? error.message;
    if (!isBenignAbortError(text)) {
      runtimeErrors.push(text);
    }
  });
  page.on('console', (message) => {
    if (message.type() !== 'error') {
      return;
    }
    const text = message.text();
    if (
      text.includes('failed_to_cast_marker_node') ||
      text.includes('rust_panic') ||
      text.includes('unreachable executed') ||
      text.toLowerCase().includes('hydration')
    ) {
      runtimeErrors.push(text);
    }
  });
  return runtimeErrors;
}

async function forceEnglish(page: Page): Promise<void> {
  await page.request.post('/admin-api/settings/ui/save', {
    form: {
      is_dark_mode: 'true',
      language: 'en-us',
    },
    maxRedirects: 0,
  });
}

async function waitForHydration(page: Page): Promise<void> {
  await expect
    .poll(
      () =>
        page.evaluate(
          () => (window as Window & { __ersatzrs_hydrated?: boolean }).__ersatzrs_hydrated === true,
        ),
      { timeout: 15_000 },
    )
    .toBe(true);
}

async function gotoHydrated(page: Page, route: string): Promise<void> {
  const response = await page.goto(route, { waitUntil: 'domcontentloaded' });
  expect(response?.status(), `GET ${route}`).toBe(200);
  await expect(page.locator('[data-not-found]')).toHaveCount(0);
  await waitForHydration(page);
}

function seedProviders(testInfo: TestInfo): ProviderSeed {
  const base = projectBase(testInfo);
  const suffix = testInfo.project.name;
  const seed = {
    plexSourceId: base + 101,
    plexLibraryId: base + 102,
    jellyfinSourceId: base + 201,
    jellyfinLibraryId: base + 202,
    embySourceId: base + 301,
    embyLibraryId: base + 302,
  };

  sqlite(`
DELETE FROM "PlexPathReplacement" WHERE "PlexMediaSourceId" = ${seed.plexSourceId};
DELETE FROM "JellyfinPathReplacement" WHERE "JellyfinMediaSourceId" = ${seed.jellyfinSourceId};
DELETE FROM "EmbyPathReplacement" WHERE "EmbyMediaSourceId" = ${seed.embySourceId};
DELETE FROM "PlexLibrary" WHERE "Id" = ${seed.plexLibraryId};
DELETE FROM "JellyfinLibrary" WHERE "Id" = ${seed.jellyfinLibraryId};
DELETE FROM "EmbyLibrary" WHERE "Id" = ${seed.embyLibraryId};
DELETE FROM "Library" WHERE "Id" IN (${seed.plexLibraryId}, ${seed.jellyfinLibraryId}, ${seed.embyLibraryId});
DELETE FROM "PlexConnection" WHERE "PlexMediaSourceId" = ${seed.plexSourceId};
DELETE FROM "JellyfinConnection" WHERE "JellyfinMediaSourceId" = ${seed.jellyfinSourceId};
DELETE FROM "EmbyConnection" WHERE "EmbyMediaSourceId" = ${seed.embySourceId};
DELETE FROM "PlexMediaSource" WHERE "Id" = ${seed.plexSourceId};
DELETE FROM "JellyfinMediaSource" WHERE "Id" = ${seed.jellyfinSourceId};
DELETE FROM "EmbyMediaSource" WHERE "Id" = ${seed.embySourceId};
DELETE FROM "MediaSource" WHERE "Id" IN (${seed.plexSourceId}, ${seed.jellyfinSourceId}, ${seed.embySourceId});

INSERT INTO "MediaSource" ("Id") VALUES (${seed.plexSourceId});
INSERT INTO "PlexMediaSource" ("Id", "ServerName", "ClientIdentifier", "ProductVersion")
  VALUES (${seed.plexSourceId}, 'E2E Plex ${suffix}', 'e2e-client-${suffix}', '1.0');
INSERT INTO "PlexConnection" ("IsActive", "Uri", "PlexMediaSourceId")
  VALUES (1, 'http://plex-e2e.test:32400', ${seed.plexSourceId});
INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId")
  VALUES (${seed.plexLibraryId}, 'E2E Plex Movies ${suffix}', 1, ${seed.plexSourceId});
INSERT INTO "PlexLibrary" ("Id", "Key", "ShouldSyncItems")
  VALUES (${seed.plexLibraryId}, 'plex-movies', 1);
REPLACE INTO "ConfigElement" ("Key", "Value")
  VALUES ('plex.current_server_auth_token', 'e2e-token');

INSERT INTO "MediaSource" ("Id") VALUES (${seed.jellyfinSourceId});
INSERT INTO "JellyfinMediaSource" ("Id", "ServerName", "OperatingSystem")
  VALUES (${seed.jellyfinSourceId}, 'E2E Jellyfin ${suffix}', 'Linux');
INSERT INTO "JellyfinConnection" ("Address", "JellyfinMediaSourceId")
  VALUES ('http://jellyfin-e2e.test:8096', ${seed.jellyfinSourceId});
INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId")
  VALUES (${seed.jellyfinLibraryId}, 'E2E Jellyfin Movies ${suffix}', 1, ${seed.jellyfinSourceId});
INSERT INTO "JellyfinLibrary" ("Id", "ItemId", "ShouldSyncItems")
  VALUES (${seed.jellyfinLibraryId}, 'jellyfin-movies', 1);
REPLACE INTO "ConfigElement" ("Key", "Value")
  VALUES ('jellyfin.current_server_api_key', 'jellyfin-key');

INSERT INTO "MediaSource" ("Id") VALUES (${seed.embySourceId});
INSERT INTO "EmbyMediaSource" ("Id", "ServerName", "OperatingSystem")
  VALUES (${seed.embySourceId}, 'E2E Emby ${suffix}', 'Linux');
INSERT INTO "EmbyConnection" ("Address", "EmbyMediaSourceId")
  VALUES ('http://emby-e2e.test:8096', ${seed.embySourceId});
INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId")
  VALUES (${seed.embyLibraryId}, 'E2E Emby Movies ${suffix}', 1, ${seed.embySourceId});
INSERT INTO "EmbyLibrary" ("Id", "ItemId", "ShouldSyncItems")
  VALUES (${seed.embyLibraryId}, 'emby-movies', 1);
REPLACE INTO "ConfigElement" ("Key", "Value")
  VALUES ('emby.current_server_api_key', 'emby-key');
`);

  return seed;
}

function seedMedia(testInfo: TestInfo): MediaSeed {
  const base = projectBase(testInfo);
  const suffix = testInfo.project.name;
  const seed = {
    collectionId: base + 401,
    collectionName: `E2E Hydration Collection ${suffix}`,
    normalMovieId: base + 402,
    normalMovieTitle: `Hydration Pending Movie ${suffix}`,
    trashMovieId: base + 403,
    trashMovieTitle: `Hydration Trash Movie ${suffix}`,
  };
  const mediaSourceId = base + 404;
  const libraryId = base + 405;
  const libraryPathId = base + 406;

  sqlite(`
DELETE FROM "CollectionItem" WHERE "MediaItemId" IN (${seed.normalMovieId}, ${seed.trashMovieId});
DELETE FROM "MovieMetadata" WHERE "MovieId" IN (${seed.normalMovieId}, ${seed.trashMovieId});
DELETE FROM "Movie" WHERE "Id" IN (${seed.normalMovieId}, ${seed.trashMovieId});
DELETE FROM "MediaItem" WHERE "Id" IN (${seed.normalMovieId}, ${seed.trashMovieId});
DELETE FROM "LibraryPath" WHERE "Id" = ${libraryPathId};
DELETE FROM "LocalLibrary" WHERE "Id" = ${libraryId};
DELETE FROM "Library" WHERE "Id" = ${libraryId};
DELETE FROM "LocalMediaSource" WHERE "Id" = ${mediaSourceId};
DELETE FROM "MediaSource" WHERE "Id" = ${mediaSourceId};
DELETE FROM "Collection" WHERE "Id" = ${seed.collectionId};

INSERT INTO "Collection" ("Id", "Name", "UseCustomPlaybackOrder")
  VALUES (${seed.collectionId}, '${sqlEscape(seed.collectionName)}', 1);
INSERT INTO "MediaSource" ("Id") VALUES (${mediaSourceId});
INSERT INTO "LocalMediaSource" ("Id") VALUES (${mediaSourceId});
INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId")
  VALUES (${libraryId}, 'E2E Hydration Movies', 1, ${mediaSourceId});
INSERT INTO "LocalLibrary" ("Id") VALUES (${libraryId});
INSERT INTO "LibraryPath" ("Id", "Path", "LibraryId")
  VALUES (${libraryPathId}, '/e2e/hydration/movies/${testInfo.project.name}', ${libraryId});

INSERT INTO "MediaItem" ("Id", "LibraryPathId", "State")
  VALUES (${seed.normalMovieId}, ${libraryPathId}, 0);
INSERT INTO "Movie" ("Id") VALUES (${seed.normalMovieId});
INSERT INTO "MovieMetadata" (
  "MovieId", "MetadataKind", "Title", "OriginalTitle", "SortTitle",
  "DateAdded", "DateUpdated", "Year"
) VALUES (
  ${seed.normalMovieId}, 0, '${sqlEscape(seed.normalMovieTitle)}', '${sqlEscape(seed.normalMovieTitle)}',
  '${sqlEscape(seed.normalMovieTitle.toLowerCase())}', '2026-06-28T00:00:00Z', '2026-06-28T00:00:00Z', 2026
);

INSERT INTO "MediaItem" ("Id", "LibraryPathId", "State")
  VALUES (${seed.trashMovieId}, ${libraryPathId}, 1);
INSERT INTO "Movie" ("Id") VALUES (${seed.trashMovieId});
INSERT INTO "MovieMetadata" (
  "MovieId", "MetadataKind", "Title", "OriginalTitle", "SortTitle",
  "DateAdded", "DateUpdated", "Year"
) VALUES (
  ${seed.trashMovieId}, 0, '${sqlEscape(seed.trashMovieTitle)}', '${sqlEscape(seed.trashMovieTitle)}',
  '${sqlEscape(seed.trashMovieTitle.toLowerCase())}', '2026-06-28T00:00:00Z', '2026-06-28T00:00:00Z', 2026
);
`);

  return seed;
}

function seedAddonLists(
  testInfo: TestInfo,
  supportsAdaptive = false,
  fixture: 'workflow' | 'defaults' = 'workflow',
): AddonListSeed {
  const base = projectBase(testInfo) + (supportsAdaptive ? 20_000 : 0)
    + (fixture === 'defaults' ? 40_000 : 0);
  const suffix = `${fixture === 'defaults' ? 'defaults-' : ''}${testInfo.project.name}${supportsAdaptive ? '-adaptive' : ''}`;
  const addonId = `org.example.e2e-lists-${suffix.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;
  const editorProviderId = `hydration-editor-${suffix}`;
  const editorSourceUrl = `https://example.invalid/lists/hydration-editor-${suffix}`;
  const importProviderId = `hydration-import-${suffix}`;
  const importSourceUrl = `https://example.invalid/lists/hydration-import-${suffix}`;
  const replacementTitle = `E2E Local Replacement ${suffix}`;
  const packageRoot = join(dirname(dbPath!), `addon-list-fixture-${suffix.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`);
  const recoveryFlagPath = join(dirname(packageRoot), `${addonId}-recovered.flag`);
  mkdirSync(packageRoot, { recursive: true });
  const editorListRecord = JSON.stringify({
    record_type: 'list',
    provider_id: editorProviderId,
    name: `E2E Recovered List ${suffix}`,
    description: 'Hydrated provider recovery proof',
  });
  const editorItemBase = {
    record_type: 'item',
    provider_id: `remote:editor-${suffix}`,
    rank: 0,
    display_title: replacementTitle,
    title: replacementTitle,
    kind: 'remote_stream',
    guids: [`fixture://editor-${suffix}`],
    source_url: `https://example.invalid/watch/editor-${suffix}`,
    content_kind: 'other_video',
    liveness: 'finite',
  };
  const editorUnavailableRecord = JSON.stringify({
    ...editorItemBase,
    availability: 'unavailable',
    availability_reason: 'fixture_missing',
  });
  const editorAvailableRecord = JSON.stringify({
    ...editorItemBase,
    availability: 'available',
  });
  const importListName = `E2E Imported Movie List ${suffix}`;
  const importListRecord = JSON.stringify({
    record_type: 'list',
    provider_id: importProviderId,
    name: importListName,
    description: 'Hydrated import override proof',
  });
  const importItemRecord = JSON.stringify({
    record_type: 'item',
    provider_id: `remote:import-${suffix}`,
    rank: 0,
    display_title: `Imported item ${suffix}`,
    title: `Imported item ${suffix}`,
    kind: 'remote_stream',
    guids: [`fixture://import-${suffix}`],
    source_url: `https://example.invalid/watch/import-${suffix}`,
    availability: 'available',
    content_kind: 'auto',
  });
  const discoverPageRecord = JSON.stringify({
    record_type: 'page',
    complete: true,
    total_hint: 1,
    revision_token: 'e2e-fixture-v1',
  });
  const shell = `#!/bin/sh
set -eu
operation=\${1:-list}
if [ "$operation" = "discover" ]; then
  request=$(cat)
  printf '%s\\n' '${discoverPageRecord}'
  case "$request" in
    *"${editorSourceUrl}"*)
      printf '%s\\n' '${editorListRecord}'
      if [ -f ../${addonId}-recovered.flag ]; then
        printf '%s\\n' '${editorAvailableRecord}'
      else
        printf '%s\\n' '${editorUnavailableRecord}'
      fi
      ;;
    *) printf '%s\\n' '${importListRecord}' '${importItemRecord}' ;;
  esac
  exit 0
fi
if [ "$ERSATZRS_MEDIA_LIST_URL" = "${editorSourceUrl}" ]; then
  printf '%s\\n' '${editorListRecord}'
  if [ -f ../${addonId}-recovered.flag ]; then
    printf '%s\\n' '${editorAvailableRecord}'
  else
    printf '%s\\n' '${editorUnavailableRecord}'
  fi
else
  printf '%s\\n' '${importListRecord}' '${importItemRecord}'
fi
`;
  writeFileSync(join(packageRoot, 'addon.sh'), shell);
  chmodSync(join(packageRoot, 'addon.sh'), 0o755);
  const batch = [
    '@echo off',
    'if /i "%~1"=="discover" (',
    `  powershell.exe -NoLogo -NoProfile -NonInteractive -Command "$request=[Console]::In.ReadToEnd(); if ($request.Contains('${editorSourceUrl}')) { exit 0 } else { exit 1 }"`,
    '  if errorlevel 1 goto discover_import',
    `  echo ${discoverPageRecord}`,
    `  echo ${editorListRecord}`,
    `  if exist "..\\${addonId}-recovered.flag" (`,
    `    echo ${editorAvailableRecord}`,
    '  ) else (',
    `    echo ${editorUnavailableRecord}`,
    '  )',
    '  exit /b 0',
    ')',
    `if "%ERSATZRS_MEDIA_LIST_URL%"=="${editorSourceUrl}" (`,
    `  echo ${editorListRecord}`,
    `  if exist "..\\${addonId}-recovered.flag" (`,
    `    echo ${editorAvailableRecord}`,
    '  ) else (',
    `    echo ${editorUnavailableRecord}`,
    '  )',
    ') else (',
    `  echo ${importListRecord}`,
    `  echo ${importItemRecord}`,
    ')',
    'exit /b 0',
    ':discover_import',
    `echo ${discoverPageRecord}`,
    `echo ${importListRecord}`,
    `echo ${importItemRecord}`,
    'exit /b 0',
    '',
  ].join('\r\n');
  writeFileSync(join(packageRoot, 'addon.cmd'), batch);
  const contentSha256 = addonContentHash(packageRoot);
  const manifest = JSON.stringify({
    manifest_version: 3,
    id: addonId,
    version: '1.0.0',
    name: { 'en-US': 'E2E List Provider' },
    summary: { 'en-US': 'E2E media-list provider' },
    icon: null,
    license: 'Zlib',
    source_url: 'https://example.invalid/e2e-addon',
    host_version: '*',
    capabilities: [
      { id: 'addon.check.v1' },
      { id: 'media-list.import.v1' },
      { id: 'media-list.list.v5' },
      ...(supportsAdaptive ? [{ id: 'media-list.source-check.v1' }] : []),
    ],
    dependencies: [],
    entrypoints: {
      any: { path: 'addon.sh', kind: 'posix_shell' },
      'win-x64': { path: 'addon.cmd', kind: 'windows_batch' },
    },
    permissions: {
      network_hosts: [],
      media_read: false,
      managed_ffmpeg: false,
      external_commands: [],
    },
    settings: [],
    panels: [],
  });
  const seed = {
    editorListId: base + 501,
    editorListName: `E2E Add-on List Editor ${suffix}`,
    addonId,
    editorProviderId,
    editorSourceUrl,
    deleteListId: base + 502,
    deleteListName: `E2E Add-on List Delete ${suffix}`,
    editorItemId: base + 503,
    replacementMediaItemId: base + 510,
    replacementMediaVersionId: base + 511,
    replacementMediaStreamId: base + 512,
    replacementTitle,
    importProviderId,
    importListName,
    importSourceUrl,
    recoveryFlagPath,
  };
  const replacementMediaSourceId = base + 513;
  const replacementLibraryId = base + 514;
  const replacementLibraryPathId = base + 515;
  const replacementMediaFileId = base + 516;

  sqlite(`
DELETE FROM "AddonMediaListItemReplacement" WHERE "AddonMediaListItemId" IN (
  SELECT "Id" FROM "AddonMediaListItem" WHERE "AddonMediaListId" IN (${seed.editorListId}, ${seed.deleteListId})
);
DELETE FROM "AddonMediaListItemGuid" WHERE "AddonMediaListItemId" IN (
  SELECT "Id" FROM "AddonMediaListItem" WHERE "AddonMediaListId" IN (${seed.editorListId}, ${seed.deleteListId})
);
DELETE FROM "AddonMediaListItem" WHERE "AddonMediaListId" IN (${seed.editorListId}, ${seed.deleteListId});
DELETE FROM "AddonMediaList" WHERE "Id" IN (${seed.editorListId}, ${seed.deleteListId});
DELETE FROM "MediaStream" WHERE "Id" = ${seed.replacementMediaStreamId};
DELETE FROM "MediaFile" WHERE "Id" = ${replacementMediaFileId};
DELETE FROM "MediaVersion" WHERE "Id" = ${seed.replacementMediaVersionId};
DELETE FROM "MovieMetadata" WHERE "MovieId" = ${seed.replacementMediaItemId};
DELETE FROM "Movie" WHERE "Id" = ${seed.replacementMediaItemId};
DELETE FROM "MediaItem" WHERE "Id" = ${seed.replacementMediaItemId};
DELETE FROM "LibraryPath" WHERE "Id" = ${replacementLibraryPathId};
DELETE FROM "LocalLibrary" WHERE "Id" = ${replacementLibraryId};
DELETE FROM "Library" WHERE "Id" = ${replacementLibraryId};
DELETE FROM "LocalMediaSource" WHERE "Id" = ${replacementMediaSourceId};
DELETE FROM "MediaSource" WHERE "Id" = ${replacementMediaSourceId};

INSERT INTO "AddonInstallation" (
  "AddonId", "Version", "Enabled", "PackageSha256", "ContentSha256",
  "ManifestJson", "InstallPath", "InstalledAt", "UpdatedAt", "TrustTier"
) VALUES (
  '${sqlEscape(addonId)}', '1.0.0', 1, 'e2e-package', '${contentSha256}',
  '${sqlEscape(manifest)}', '${sqlEscape(packageRoot)}', '2026-08-14T00:00:00Z',
  '2026-08-14T00:00:00Z', 'verified'
) ON CONFLICT("AddonId") DO UPDATE SET
  "Version" = excluded."Version",
  "Enabled" = excluded."Enabled",
  "ContentSha256" = excluded."ContentSha256",
  "ManifestJson" = excluded."ManifestJson",
  "InstallPath" = excluded."InstallPath",
  "UpdatedAt" = excluded."UpdatedAt";

INSERT INTO "AddonMediaList" (
  "Id", "AddonId", "ProviderId", "SourceUrl", "Name", "Description", "ItemCount",
  "AutoRefresh", "GeneratePlaylist", "ReviewState", "PublishedRevision"
) VALUES (
  ${seed.editorListId}, '${sqlEscape(addonId)}', '${sqlEscape(seed.editorProviderId)}',
  '${sqlEscape(seed.editorSourceUrl)}',
  '${sqlEscape(seed.editorListName)}', 'Editor proof', 1, 0, 1, 2, 1
);
INSERT INTO "AddonMediaListItem" (
  "Id", "AddonMediaListId", "ProviderId", "DisplayTitle", "Kind", "Rank", "Title",
  "Availability", "AvailabilityReason", "ContentKind"
) VALUES (
  ${seed.editorItemId}, ${seed.editorListId}, 'remote:editor-${suffix}',
  '${sqlEscape(seed.replacementTitle)}', 4, 0, '${sqlEscape(seed.replacementTitle)}',
  1, 'fixture_missing', 4
);

INSERT INTO "AddonMediaListImportJob" (
  "AddonMediaListId", "Generation", "State", "RecordCapability", "RequestedFolder",
  "TotalHint", "DiscoveredCount", "CreatedAt", "UpdatedAt", "LastProgressAt", "CompletedAt"
) VALUES (
  ${seed.editorListId}, 1, 3, 'media-list.list.v5', 'operator-folder',
  0, 0, '2026-08-23T00:00:00Z', '2026-08-23T00:00:00Z',
  '2026-08-23T00:00:00Z', '2026-08-23T00:00:00Z'
);

INSERT INTO "AddonMediaList" (
  "Id", "AddonId", "ProviderId", "SourceUrl", "Name", "Description", "ItemCount",
  "AutoRefresh", "GeneratePlaylist"
) VALUES (
  ${seed.deleteListId}, '${sqlEscape(addonId)}', 'hydration-delete-${suffix}',
  'https://example.invalid/lists/hydration-delete-${suffix}',
  '${sqlEscape(seed.deleteListName)}', 'Delete proof', 0, 0, 0
);

INSERT INTO "MediaSource" ("Id") VALUES (${replacementMediaSourceId});
INSERT INTO "LocalMediaSource" ("Id") VALUES (${replacementMediaSourceId});
INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId")
  VALUES (${replacementLibraryId}, 'E2E Replacement Movies', 1, ${replacementMediaSourceId});
INSERT INTO "LocalLibrary" ("Id") VALUES (${replacementLibraryId});
INSERT INTO "LibraryPath" ("Id", "Path", "LibraryId")
  VALUES (${replacementLibraryPathId}, '/e2e/addon-replacements/${suffix}', ${replacementLibraryId});
INSERT INTO "MediaItem" ("Id", "LibraryPathId", "State")
  VALUES (${seed.replacementMediaItemId}, ${replacementLibraryPathId}, 0);
INSERT INTO "Movie" ("Id") VALUES (${seed.replacementMediaItemId});
INSERT INTO "MovieMetadata" (
  "MovieId", "MetadataKind", "Title", "OriginalTitle", "SortTitle",
  "DateAdded", "DateUpdated", "Year"
) VALUES (
  ${seed.replacementMediaItemId}, 0, '${sqlEscape(seed.replacementTitle)}',
  '${sqlEscape(seed.replacementTitle)}', '${sqlEscape(seed.replacementTitle.toLowerCase())}',
  '2026-08-15T00:00:00Z', '2026-08-15T00:00:00Z', 2026
);
INSERT INTO "MediaVersion" (
  "Id", "DateAdded", "DateUpdated", "Duration", "Height", "MovieId",
  "VideoScanKind", "Width"
) VALUES (
  ${seed.replacementMediaVersionId}, '2026-08-15T00:00:00Z', '2026-08-15T00:00:00Z',
  '00:01:00', 1080, ${seed.replacementMediaItemId}, 0, 1920
);
INSERT INTO "MediaFile" ("Id", "MediaVersionId", "Path", "PathHash")
  VALUES (${replacementMediaFileId}, ${seed.replacementMediaVersionId},
          '/e2e/addon-replacements/${suffix}/replacement.mp4',
          'e2e-replacement-hash-${sqlEscape(suffix)}');
INSERT INTO "MediaStream" (
  "Id", "Index", "Codec", "MediaStreamKind", "Channels", "Default", "Forced",
  "MediaVersionId", "AttachedPic"
) VALUES (
  ${seed.replacementMediaStreamId}, 2, 'h264', 1, 0, 1, 0,
  ${seed.replacementMediaVersionId}, 0
);
`);

  return seed;
}

test.describe('pending hydration route parity', () => {
  test.skip(!dbPath, 'E2E_DB_PATH or ERSATZRS_DB_PATH is required to seed pending hydration routes');

  test('provider source detail routes hydrate and persist connection edits', async ({ page }, testInfo) => {
    const runtimeErrors = watchRuntimeErrors(page);
    const seed = seedProviders(testInfo);
    await forceEnglish(page);

    await gotoHydrated(page, '/media/sources/jellyfin');
    const jellyfinRow = page
      .locator('tr')
      .filter({ hasText: `E2E Jellyfin ${testInfo.project.name}` });
    await expect(jellyfinRow).toBeVisible();
    await expect(jellyfinRow.getByRole('link', { name: /^libraries$/i })).toHaveAttribute(
      'href',
      `/media/sources/jellyfin/${seed.jellyfinSourceId}/libraries`,
    );
    await expect(jellyfinRow.getByRole('link', { name: /^paths$/i })).toHaveAttribute(
      'href',
      `/media/sources/jellyfin/${seed.jellyfinSourceId}/paths`,
    );

    await gotoHydrated(page, '/media/sources/jellyfin/edit');
    await page.locator('input[type="url"]').fill('');
    await page.getByRole('button', { name: /^save$/i }).click();
    await expect(page.getByText(/address.*required/i)).toBeVisible();

    await gotoHydrated(page, '/media/sources/emby');
    await expect(page.getByText(`E2E Emby ${testInfo.project.name}`)).toBeVisible();
    await gotoHydrated(page, '/media/sources/emby/edit');
    // Saving a connection discovers the server and reconciles libraries by item ID.
    const emby = createServer((request, response) => {
      response.setHeader('Content-Type', 'application/json');
      const path = new URL(request.url ?? '/', 'http://localhost').pathname;
      if (path === '/System/Info') {
        return response.end(JSON.stringify({ ServerName: `E2E Emby ${testInfo.project.name}`, OperatingSystem: 'Linux' }));
      }
      if (path === '/Library/VirtualFolders') {
        return response.end(JSON.stringify([
          { Name: `E2E Emby Movies ${testInfo.project.name}`, ItemId: 'emby-movies', CollectionType: 'movies' },
        ]));
      }
      response.writeHead(404).end();
    });
    try {
      await new Promise<void>((resolve, reject) => {
        emby.once('error', reject);
        emby.listen(0, '127.0.0.1', resolve);
      });
      const listener = emby.address();
      if (!listener || typeof listener === 'string') throw new Error('Missing local Emby fixture');
      const address = `http://127.0.0.1:${listener.port}`;
      await page.locator('input[type="url"]').fill(address);
      await page.locator('input[type="password"]').fill('updated-emby-key');
      await page.getByRole('button', { name: /^save$/i }).click();
      await expect(page).toHaveURL(/\/media\/sources\/emby$/);
      expect(sqlite(`
SELECT "Address" FROM "EmbyConnection" WHERE "EmbyMediaSourceId" = ${seed.embySourceId};
`)).toBe(address);
    } finally {
      emby.close();
    }

    expect(runtimeErrors).toEqual([]);
  });

  const providers = [['plex', 'Plex'], ['jellyfin', 'Jellyfin'], ['emby', 'Emby']] as const;
  for (const [slug, label] of providers) {
    test(`${label} libraries and path replacements persist across reloads`, async ({ page }, testInfo) => {
      const runtimeErrors = watchRuntimeErrors(page);
      const seed = seedProviders(testInfo);
      const sourceId = seed[`${slug}SourceId`];
      const libraryId = seed[`${slug}LibraryId`];
      await forceEnglish(page);
      await gotoHydrated(page, `/media/sources/${slug}/${sourceId}/libraries`);
      await expect(page.getByRole('heading', { name: `${label} Libraries` })).toBeVisible();
      await expect(page.getByText(`E2E ${label} Movies ${testInfo.project.name}`)).toBeVisible();
      const checkbox = page.locator('tbody input[type="checkbox"]').first();
      await expect(checkbox).toBeChecked();
      await checkbox.uncheck();
      await page.getByRole('button', { name: /^save$/i }).click();
      await expect(page.getByText('Saved').first()).toBeVisible();
      expect(sqlite(`SELECT "ShouldSyncItems" FROM "${label}Library" WHERE "Id" = ${libraryId};`)).toBe(
        '0',
      );

      await gotoHydrated(page, `/media/sources/${slug}/${sourceId}/libraries`);
      await expect(checkbox).toBeVisible();
      await expect(checkbox).not.toBeChecked();

      const pathsUrl = `/media/sources/${slug}/${sourceId}/paths`;
      const add = page.getByRole('button', { name: /^add$/i });
      const save = page.getByRole('button', { name: /^save$/i });
      await gotoHydrated(page, pathsUrl);
      await expect(page.getByRole('heading', { name: `${label} Path Replacements` })).toBeVisible();
      await expect(add).toBeEnabled();
      await expect(save).toBeDisabled();
      const suffix = testInfo.project.name;
      for (const name of ['remote', 'second']) {
        await page.getByPlaceholder('/remote/path').fill(`/${slug}/${name}/${suffix}`);
        await page.getByPlaceholder('/local/path').fill(`/local/${slug}/${name}/${suffix}`);
        await add.click();
        await expect(page.getByText(`/${slug}/${name}/${suffix}`, { exact: true })).toBeVisible();
      }
      await save.click();
      await expect(page.getByText('Saved').first()).toBeVisible();
      expect(sqlite(`
SELECT COUNT(*) FROM "${label}PathReplacement"
WHERE "${label}MediaSourceId" = ${sourceId}
  AND "${label}Path" = '/${slug}/remote/${suffix}';
`)).toBe('1');

      // The server supplies the paths with the page. Hold hydration until we
      // have checked the actual controls before the editor applies those rows.
      let release!: () => void;
      const held = new Promise<void>(resolve => { release = resolve; });
      await page.route('**/pkg/*.wasm', async route => {
        await held;
        await route.continue();
      });
      try {
        const response = await page.goto(pathsUrl, { waitUntil: 'domcontentloaded' });
        expect(response?.status()).toBe(200);
        await expect(page.locator('[data-not-found]')).toHaveCount(0);
        await expect.poll(() => page.evaluate(() =>
          (window as Window & { __ersatzrs_hydration_phase?: string }).__ersatzrs_hydration_phase,
        )).toBe('initializing-wasm');
        await expect(save).toBeDisabled();
        await expect(add).toBeDisabled();
      } finally {
        release();
      }
      await waitForHydration(page);
      await page.unroute('**/pkg/*.wasm');
      const path = page.getByRole('row').filter({ hasText: `/${slug}/remote/${suffix}` });
      await expect(path).toContainText(`/local/${slug}/remote/${suffix}`);
      await path.getByRole('button', { name: /^remove$/i }).click();
      await expect(path).toHaveCount(0);
      await save.click();
      await expect(page.getByText('Saved').first()).toBeVisible();
      expect(sqlite(`
SELECT "${label}Path", "LocalPath" FROM "${label}PathReplacement"
WHERE "${label}MediaSourceId" = ${sourceId};
`)).toBe(`/${slug}/second/${suffix}|/local/${slug}/second/${suffix}`);
      await gotoHydrated(page, pathsUrl);
      await expect(page.getByText(`/${slug}/second/${suffix}`, { exact: true })).toBeVisible();
      await expect(path).toHaveCount(0);

      const remove = page.getByRole('button', { name: /^remove$/i });
      const empty = page.getByText('No path replacements.', { exact: true });
      const countPaths = () => sqlite(`
SELECT COUNT(*) FROM "${label}PathReplacement" WHERE "${label}MediaSourceId" = ${sourceId};
`);
      await remove.click();
      await expect(empty).toBeVisible();
      expect(countPaths()).toBe('1');
      await save.click();
      await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
      await expect(save).toBeDisabled();
      expect(countPaths()).toBe('0');

      await page.getByRole('link', { name: `← ${label}`, exact: true }).click();
      await page.locator(`a[href="${pathsUrl}"]`).click();
      await expect(page).toHaveURL(pathsUrl);
      await waitForHydration(page);
      // The initial placeholder can look empty before the stored rows arrive.
      await expect(add).toBeEnabled();
      await expect(save).toBeDisabled();
      await expect(empty).toBeVisible();
      await expect(remove).toHaveCount(0);
      expect(runtimeErrors).toEqual([]);
    });
  }

  test('remote editors block saving when stored rows cannot be loaded', async ({ page }, testInfo) => {
    const runtimeErrors = watchRuntimeErrors(page);
    const seed = seedProviders(testInfo);
    const { embySourceId, embyLibraryId } = seed;
    await forceEnglish(page);
    const expectBlocked = async (url: string) => {
      await gotoHydrated(page, url);
      await expect(page.getByText(/^An error occurred\./)).toBeVisible();
      await expect(page.getByRole('button', { name: /^save$/i })).toBeDisabled();
    };
    // Invalid UTF-8 in the fixture exercises the actual loaders, including SSR.
    try {
      sqlite(`
UPDATE "Library" SET "Name" = CAST(X'FF' AS TEXT) WHERE "Id" = ${embyLibraryId};
`);
      await expectBlocked(`/media/sources/emby/${embySourceId}/libraries`);
    } finally {
      sqlite(`
UPDATE "Library" SET "Name" = 'E2E Emby Movies ${sqlEscape(testInfo.project.name)}' WHERE "Id" = ${embyLibraryId};
`);
    }
    for (const [slug, label] of providers) {
      const sourceId = seed[`${slug}SourceId`];
      const rows = `"${label}PathReplacement" WHERE "${label}MediaSourceId" = ${sourceId}`;
      try {
        sqlite(`
INSERT INTO "${label}PathReplacement" ("${label}MediaSourceId", "${label}Path", "LocalPath")
  VALUES (${sourceId}, '/remote', CAST(X'FF' AS TEXT));
`);
        await expectBlocked(`/media/sources/${slug}/${sourceId}/paths`);
        await expect(page.getByRole('button', { name: /^add$/i })).toBeDisabled();
        expect(sqlite(`SELECT "${label}Path", hex("LocalPath") FROM ${rows};`)).toBe('/remote|FF');
      } finally {
        sqlite(`DELETE FROM ${rows};`);
      }
    }
    expect(runtimeErrors).toEqual([]);
  });

  test('movies overflow menu and trash actions hydrate with seeded media', async ({ page }, testInfo) => {
    const runtimeErrors = watchRuntimeErrors(page);
    const seed = seedMedia(testInfo);
    await forceEnglish(page);

    await gotoHydrated(page, `/media/movies?query=${encodeURIComponent(seed.normalMovieTitle)}`);
    await expect(page.getByRole('heading', { name: 'Movies' })).toBeVisible();
    await expect(page.getByText(seed.normalMovieTitle)).toBeVisible();
    await page.getByRole('button', { name: /item actions/i }).first().click();
    await expect(page.getByRole('menuitem', { name: /^add to collection$/i })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: /^show media info$/i })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: /^troubleshoot playback$/i })).toHaveAttribute(
      'href',
      `/system/troubleshooting/playback?mediaItem=${seed.normalMovieId}`,
    );
    await page.getByRole('menuitem', { name: /^add to collection$/i }).click();
    const collectionDialog = page
      .locator('div[class*="panel"]')
      .filter({ has: page.getByRole('heading', { name: /^add to collection$/i }) })
      .last();
    await expect(collectionDialog).toBeVisible();
    await expect(collectionDialog.getByText(/1 selected items/i)).toBeVisible();
    await collectionDialog.getByRole('button', { name: /^cancel$/i }).click();

    await gotoHydrated(page, '/media/trash');
    await expect(page.getByText(seed.trashMovieTitle)).toBeVisible();
    await page.locator('section#movies input[type="checkbox"]').first().check();
    await page.getByRole('button', { name: /delete selected/i }).click();
    let deleteDialog = page
      .locator('div[class*="panel"]')
      .filter({ has: page.getByRole('heading', { name: 'Confirm Delete' }) })
      .last();
    await expect(deleteDialog).toBeVisible();
    await deleteDialog.getByRole('button', { name: /^cancel$/i }).click();
    await page.getByRole('button', { name: /^empty trash$/i }).click();
    const emptyDialog = page
      .locator('div[class*="panel"]')
      .filter({ has: page.getByRole('heading', { name: 'Empty Trash' }) })
      .last();
    await expect(emptyDialog).toBeVisible();
    await emptyDialog.getByRole('button', { name: /^delete all$/i }).click();
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "MediaItem" WHERE "Id" = ${seed.trashMovieId};
`)).toBe('0');

    expect(runtimeErrors).toEqual([]);
  });

  test('new add-on lists default to adaptive without overwriting explicit or saved cadence', async ({
    page, browser,
  }, testInfo) => {
    const runtimeErrors = watchRuntimeErrors(page);
    const fixed = seedAddonLists(testInfo, false, 'defaults');
    const adaptive = seedAddonLists(testInfo, true, 'defaults');
    const savedCadence = sqlite(`SELECT "RefreshCadence" FROM "AddonMediaList" WHERE "Id" = ${fixed.editorListId};`);
    await forceEnglish(page);
    await gotoHydrated(page, '/media/addon-lists/add');
    const cadence = page.getByRole('combobox', { name: 'Automatic Refresh' });
    const provider = page.getByLabel('Add-on', { exact: true });
    await expect(cadence).toHaveValue('adaptive');
    await provider.selectOption(fixed.addonId);
    await expect(cadence).toHaveValue('daily');
    await expect(cadence.locator('option[value="adaptive"]')).toHaveJSProperty('disabled', true);
    await provider.selectOption(adaptive.addonId);
    await expect(cadence).toHaveValue('adaptive');
    await cadence.selectOption('monthly');
    await provider.selectOption(fixed.addonId);
    await expect(cadence).toHaveValue('monthly');
    await provider.selectOption(adaptive.addonId);
    await expect(cadence).toHaveValue('monthly');

    const noJs = await browser.newContext({
      javaScriptEnabled: false,
      baseURL: new URL(page.url()).origin,
    });
    try {
      const ssrPage = await noJs.newPage();
      await forceEnglish(ssrPage);
      await ssrPage.goto(`/media/addon-lists/add?addon_id=${encodeURIComponent(adaptive.addonId)}`);
      await expect(ssrPage.getByRole('combobox', { name: 'Automatic Refresh' })).toHaveValue('adaptive');
      await ssrPage.goto(`/media/addon-lists/add?addon_id=${encodeURIComponent(fixed.addonId)}`);
      await expect(ssrPage.getByRole('combobox', { name: 'Automatic Refresh' })).toHaveValue('daily');
    } finally {
      await noJs.close();
    }
    expect(sqlite(`SELECT "RefreshCadence" FROM "AddonMediaList" WHERE "Id" = ${fixed.editorListId};`)).toBe(savedCadence);
    expect(runtimeErrors).toEqual([]);
  });

  test('add-on list import, overrides, replacement lifecycle, and recovery stay hydrated', async ({
    page,
  }, testInfo) => {
    test.setTimeout(180_000);
    const runtimeErrors = watchRuntimeErrors(page);
    const seed = seedAddonLists(testInfo);
    await forceEnglish(page);

    await gotoHydrated(page, '/media/addon-lists');
    await expect(page.getByRole('link', { name: seed.editorListName, exact: true })).toBeVisible();
    await page.getByRole('link', { name: /^add add-on list$/i }).click();
    await expect(page).toHaveURL(/\/media\/addon-lists\/add$/);
    await waitForHydration(page);
    // ADR 0072: the URL comes first and the add-on selection below it starts
    // empty, so an unclaimed host still needs an explicit choice.
    await expect(page.getByLabel('Add-on', { exact: true })).toHaveValue('');
    await page.getByLabel('Add-on list URL').fill(seed.importSourceUrl);
    await page.getByLabel('Add-on', { exact: true }).selectOption(seed.addonId);
    await page.getByLabel('Collection Type', { exact: true }).selectOption('movies');
    const addRefreshCadence = page.getByRole('combobox', { name: 'Automatic Refresh' });
    await expect(addRefreshCadence).toHaveValue('daily');
    // toBeDisabled follows this option's enclosing label to the enabled select.
    await expect(addRefreshCadence.locator('option[value="adaptive"]')).toHaveJSProperty('disabled', true);
    await page.getByLabel('Storage folder').fill(`E2E Import ${testInfo.project.name}`);
    await page.getByRole('button', { name: 'Import overview' }).click();
    await expect(page).toHaveURL(/\/media\/addon-lists\/\d+\?import=1$/);
    await waitForHydration(page);
    await expect.poll(() => sqlite(`
SELECT "ContentKindOverride" || ',' || "RefreshCadence" FROM "AddonMediaList"
WHERE "AddonId" = '${sqlEscape(seed.addonId)}'
  AND "ProviderId" = '${sqlEscape(seed.importProviderId)}';
`)).toBe('2,0');
    await expect.poll(() => sqlite(`
SELECT job."State" FROM "AddonMediaListImportJob" job
JOIN "AddonMediaList" list ON list."Id" = job."AddonMediaListId"
WHERE list."AddonId" = '${sqlEscape(seed.addonId)}'
  AND list."ProviderId" = '${sqlEscape(seed.importProviderId)}'
ORDER BY job."Generation" DESC LIMIT 1;
`), { timeout: 30_000 }).toBe('3');
    await page.reload();
    await waitForHydration(page);
    await page.locator('button[formaction$="/settings"]').click();
    await waitForHydration(page);
    await expect(page.getByRole('textbox', { name: 'Title', exact: true })).toHaveValue(seed.importListName);

    await gotoHydrated(page, '/media/addon-lists');
    const editorRow = page.locator('tr').filter({ hasText: seed.editorListName });
    const listTable = editorRow.locator('xpath=ancestor::table');
    await expect(listTable.locator('thead th').nth(0).getByRole('button', { name: 'Sort by Name', exact: true })).toBeVisible();
    await expect(listTable.locator('thead th').nth(0)).toHaveAttribute('aria-sort', 'ascending');
    await expect(listTable.locator('thead th').nth(1)).toHaveText('Source ID');
    await expect(
      editorRow.getByRole('link', { name: seed.editorListName, exact: true }),
    ).toHaveAttribute('href', `/media/addon-lists/${seed.editorListId}`);
    await expect(editorRow.getByRole('link', { name: /^search add-on list$/i })).toHaveAttribute(
      'href',
      `/search?query=addon_list%3a${seed.editorListId}`,
    );
    await editorRow.getByRole('button', { name: /^match add-on list items$/i }).click();
    await expect.poll(() => sqlite(`
SELECT COALESCE("PlaylistId", '') FROM "AddonMediaList" WHERE "Id" = ${seed.editorListId};
`)).not.toBe('');
    const generatedPlaylistId = sqlite(`
SELECT "PlaylistId" FROM "AddonMediaList" WHERE "Id" = ${seed.editorListId};
`);
    const deleteRow = page.locator('tr').filter({ hasText: seed.deleteListName });
    await deleteRow.getByRole('button', { name: /^delete add-on list$/i }).click();
    const deleteDialog = page
      .locator('div[class*="panel"]')
      .filter({ has: page.getByRole('heading', { name: 'Confirm Delete' }) })
      .last();
    await expect(deleteDialog).toBeVisible();
    await deleteDialog.getByRole('button', { name: /^delete$/i }).click();
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "AddonMediaList" WHERE "Id" = ${seed.deleteListId};
`)).toBe('0');

    // A package can lose its source-check capability after Adaptive was saved.
    // Keep that value visible and submittable so unrelated edits do not silently
    // replace it with the form default.
    sqlite(`
UPDATE "AddonMediaList" SET "RefreshCadence" = 5 WHERE "Id" = ${seed.editorListId};
`);
    const listRoute = `/media/addon-lists/${seed.editorListId}`;
    const itemRoute = `${listRoute}/items/${seed.editorItemId}`;
    const submitTask = async (intent: string) => {
      await Promise.all([
        page.waitForEvent('framenavigated', frame => frame === page.mainFrame()),
        page.locator(`button[name="intent"][value="${intent}"]`).first().click(),
      ]);
      await waitForHydration(page);
      await expect(page.locator('#workspace-errors')).toHaveCount(0);
    };
    await gotoHydrated(page, `${listRoute}/settings`);
    await expect(page.locator('form#addon-list-workspace')).toHaveCount(1);
    await page.getByLabel('Collection Type', { exact: true }).selectOption('other_videos');
    const refreshCadence = page.getByRole('combobox', { name: 'Automatic Refresh' });
    await expect(refreshCadence).toHaveValue('adaptive');
    await expect(refreshCadence.locator('option[value="adaptive"]')).toBeEnabled();
    await expect(page.getByText(/^Adaptive refresh is unavailable because/)).toBeVisible();
    await refreshCadence.selectOption('weekly');
    await expect(page.locator('#source dt').filter({ hasText: 'Last successful refresh' })).toBeVisible();
    await page.locator('input[type="checkbox"][name="generate_playlist"]').uncheck();
    await submitTask('save');
    await expect(page).toHaveURL(new RegExp(`${listRoute}/settings$`));

    expect(sqlite(`
SELECT "RefreshCadence" || ',' || "GeneratePlaylist" || ',' || "RequestedPresentationKind"
FROM "AddonMediaList" WHERE "Id" = ${seed.editorListId};
`)).toBe('1,0,5');
    // Saving edits the review draft but leaves the published playlist intact.
    expect(sqlite(`
SELECT COALESCE("PlaylistId", '') FROM "AddonMediaList" WHERE "Id" = ${seed.editorListId};
`)).toBe(generatedPlaylistId);
    expect(sqlite(`
SELECT COUNT(*) FROM "Playlist" WHERE "Id" = ${generatedPlaylistId};
`)).toBe('1');

    await gotoHydrated(page, listRoute);
    await page.locator(`#item-${seed.editorItemId} .row-title`).click();
    await waitForHydration(page);
    await expect(page).toHaveURL(itemRoute);
    // Classification and replacement now belong to the dedicated item task.
    await expect(page.getByRole('combobox', { name: 'Media Kind' })).toBeVisible();
    const chooseReplacement = async () => {
      const disclosure = page.locator('#item-replacement');
      if (await disclosure.getAttribute('open') === null) {
        await disclosure.locator('summary').click();
      }
      await page.getByLabel('Search local media', { exact: true }).fill(seed.replacementTitle);
      await submitTask('replacement-search');
      await expect(page.locator('.replacement-result').filter({ hasText: seed.replacementTitle })).toBeVisible();
      await submitTask(`replacement:${seed.replacementMediaItemId}:${seed.replacementMediaVersionId}`);
      await expect(disclosure).toContainText('Replacement change is unsaved.');
      expect(sqlite(`SELECT COUNT(*) FROM "AddonMediaListItemReplacement" WHERE "AddonMediaListItemId" = ${seed.editorItemId};`)).toBe('0');
      await submitTask('save');
    };
    await chooseReplacement();
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "AddonMediaListItemReplacement"
WHERE "AddonMediaListItemId" = ${seed.editorItemId}
  AND "MediaItemId" = ${seed.replacementMediaItemId}
  AND "MediaVersionId" = ${seed.replacementMediaVersionId};
`)).toBe('1');
    await expect(page.locator('#item-replacement summary')).toContainText(seed.replacementTitle);
    await expect(page.getByText('Invalid replacement', { exact: true })).toBeHidden();

    sqlite(`DELETE FROM "MediaStream" WHERE "Id" = ${seed.replacementMediaStreamId};`);
    await gotoHydrated(page, itemRoute);
    await expect(page.getByText('Invalid replacement', { exact: true })).toBeVisible();
    await submitTask('replacement-clear');
    expect(sqlite(`SELECT COUNT(*) FROM "AddonMediaListItemReplacement" WHERE "AddonMediaListItemId" = ${seed.editorItemId};`)).toBe('1');
    await submitTask('save');
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "AddonMediaListItemReplacement"
WHERE "AddonMediaListItemId" = ${seed.editorItemId};
`)).toBe('0');

    sqlite(`
INSERT INTO "MediaStream" (
  "Id", "Index", "Codec", "MediaStreamKind", "Channels", "Default", "Forced",
  "MediaVersionId", "AttachedPic"
) VALUES (
  ${seed.replacementMediaStreamId}, 2, 'h264', 1, 0, 1, 0,
  ${seed.replacementMediaVersionId}, 0
);
`);
    await gotoHydrated(page, itemRoute);
    await chooseReplacement();
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "AddonMediaListItemReplacement"
WHERE "AddonMediaListItemId" = ${seed.editorItemId};
`)).toBe('1');

    writeFileSync(seed.recoveryFlagPath, 'recovered\n');
    await gotoHydrated(page, `/media/addon-lists/${seed.editorListId}`);
    await page.locator('.publication-summary details > summary').click();
    await expect(page.getByRole('heading', { name: 'Empty import needs retry', exact: true })).toBeVisible();
    await page.getByRole('button', { name: /^retry import now$/i }).click();
    // Manual retry still respects the shared provider cooldown.
    await expect.poll(() => sqlite(`
SELECT "State" || ',' || "DiscoveredCount"
FROM "AddonMediaListImportJob"
WHERE "AddonMediaListId" = ${seed.editorListId}
ORDER BY "Generation" DESC LIMIT 1;
`), { timeout: 30_000 }).toBe('3,1');
    await expect.poll(() => sqlite(`
SELECT "Availability" FROM "AddonMediaListItem"
WHERE "Id" = ${seed.editorItemId};
`)).toBe('0');
    expect(sqlite(`
SELECT COUNT(*) FROM "AddonMediaListItemReplacement"
WHERE "AddonMediaListItemId" = ${seed.editorItemId};
`)).toBe('1');

    await gotoHydrated(page, itemRoute);
    // Recovery updates the same row in place and removes its review status.
    await expect(page.locator('.item-status')).toContainText('Available');
    await expect(page.locator('#item-replacement summary')).toContainText(seed.replacementTitle);
    await expect(page.getByText('Invalid replacement', { exact: true })).toBeHidden();
    expect(runtimeErrors).toEqual([]);
  });

  test('filler presets and rerun collections keep POST save/delete fallbacks', async ({
    page,
  }, testInfo) => {
    const runtimeErrors = watchRuntimeErrors(page);
    const seed = seedMedia(testInfo);
    await forceEnglish(page);

    const fillerName = `E2E Filler Fallback ${testInfo.project.name}`;
    await gotoHydrated(page, '/media/filler/presets/add');
    await expect(page.locator('form[action="/admin-api/filler-presets/save"]')).toBeVisible();
    await page.request.post('/admin-api/filler-presets/save', {
      form: {
        id: '0',
        name: fillerName,
        filler_kind: '1',
        filler_mode: '1',
        duration_hours: '0',
        duration_minutes: '0',
        duration_seconds: '1',
        count: '',
        pad_to_nearest_minute: '',
        allow_watermarks: 'true',
        collection_type: '0',
        collection_id: seed.collectionId.toString(),
        media_item_id: '',
        multi_collection_id: '',
        smart_collection_id: '',
        playlist_id: '',
        expression: '',
      },
      maxRedirects: 0,
    });
    expect(sqlite(`
SELECT COUNT(*) FROM "FillerPreset" WHERE "Name" = '${sqlEscape(fillerName)}';
`)).toBe('1');
    const fillerId = sqlite(`
SELECT "Id" FROM "FillerPreset" WHERE "Name" = '${sqlEscape(fillerName)}' LIMIT 1;
`);
    await page.request.post('/admin-api/filler-presets/delete', {
      form: { id: fillerId },
      maxRedirects: 0,
    });
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "FillerPreset" WHERE "Name" = '${sqlEscape(fillerName)}';
`)).toBe('0');

    const rerunName = `E2E Rerun Fallback ${testInfo.project.name}`;
    await gotoHydrated(page, '/media/rerun-collections/add');
    await expect(page.locator('form[action="/admin-api/rerun-collections/save"]')).toBeVisible();
    await page.request.post('/admin-api/rerun-collections/save', {
      form: {
        id: '0',
        name: rerunName,
        collection_type: '0',
        collection_id: seed.collectionId.toString(),
        media_item_id: '',
        multi_collection_id: '',
        smart_collection_id: '',
        first_run_playback_order: '0',
        rerun_playback_order: '0',
      },
      maxRedirects: 0,
    });
    expect(sqlite(`
SELECT COUNT(*) FROM "RerunCollection" WHERE "Name" = '${sqlEscape(rerunName)}';
`)).toBe('1');
    const rerunId = sqlite(`
SELECT "Id" FROM "RerunCollection" WHERE "Name" = '${sqlEscape(rerunName)}' LIMIT 1;
`);
    await page.request.post('/admin-api/rerun-collections/delete', {
      form: { id: rerunId },
      maxRedirects: 0,
    });
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "RerunCollection" WHERE "Name" = '${sqlEscape(rerunName)}';
`)).toBe('0');

    expect(runtimeErrors).toEqual([]);
  });
});
