import { expect, Locator, Page, TestInfo, test } from '@playwright/test';
import { execFileSync } from 'child_process';
import { mkdirSync, writeFileSync } from 'fs';
import path from 'path';

const dbPath = process.env.E2E_DB_PATH ?? process.env.ERSATZRS_DB_PATH;

type Seed = {
  mediaSourceId: number;
  libraryId: number;
  libraryPathId: number;
  collectionId: number;
  collectionName: string;
  playlistGroupId: number;
  playlistGroupName: string;
  playlistId: number;
  playlistName: string;
  artistId: number;
  artistMetadataId: number;
  musicVideoId: number;
  musicVideoMetadataId: number;
  secondMusicVideoId: number;
  secondMusicVideoMetadataId: number;
  songId: number;
  songMetadataId: number;
  imageId: number;
  imageMetadataId: number;
  artistTitle: string;
  musicVideoTitle: string;
  secondMusicVideoTitle: string;
  songTitle: string;
  imageTitle: string;
};

const TINY_PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
  'base64',
);

function projectBase(testInfo: TestInfo): number {
  const projectOffset = Array.from(testInfo.project.name).reduce(
    (total, char) => total + char.charCodeAt(0),
    0,
  ) * 100;
  return 360_000 + projectOffset;
}

function sqlEscape(value: string): string {
  return value.replace(/'/g, "''");
}

function sqlite(sql: string): string {
  if (!dbPath) {
    throw new Error('E2E_DB_PATH or ERSATZRS_DB_PATH is required for media-browser seeding');
  }
  return execFileSync('sqlite3', [dbPath], {
    input: `.timeout 10000\n${sql}`,
    encoding: 'utf8',
  }).trim();
}

function writeArtworkFixture(fileName: string): void {
  if (!dbPath) {
    throw new Error('E2E_DB_PATH or ERSATZRS_DB_PATH is required for artwork fixtures');
  }
  const root = path.join(path.dirname(dbPath), 'home', '.ersatzrs', 'data', 'artwork');
  for (const kind of ['thumbnails', 'fanart', 'posters']) {
    mkdirSync(path.join(root, kind), { recursive: true });
    writeFileSync(path.join(root, kind, fileName), TINY_PNG);
  }
}

function seedForProject(testInfo: TestInfo): Seed {
  const base = projectBase(testInfo);
  const suffix = testInfo.project.name;
  return {
    mediaSourceId: base + 1,
    libraryId: base + 2,
    libraryPathId: base + 3,
    collectionId: base + 4,
    collectionName: `E2E Browser Collection ${suffix}`,
    playlistGroupId: base + 5,
    playlistGroupName: `E2E Browser Playlist Group ${suffix}`,
    playlistId: base + 6,
    playlistName: `E2E Browser Playlist ${suffix}`,
    artistId: base + 10,
    artistMetadataId: base + 11,
    musicVideoId: base + 12,
    musicVideoMetadataId: base + 13,
    secondMusicVideoId: base + 18,
    secondMusicVideoMetadataId: base + 19,
    songId: base + 14,
    songMetadataId: base + 15,
    imageId: base + 16,
    imageMetadataId: base + 17,
    artistTitle: `E2E Browser Artist ${suffix}`,
    musicVideoTitle: `E2E Browser Music Video ${suffix}`,
    secondMusicVideoTitle: `E2E Browser Music Video Deux ${suffix}`,
    songTitle: `E2E Browser Song ${suffix}`,
    imageTitle: `E2E Browser Image ${suffix}`,
  };
}

function seedMediaBrowserActions(testInfo: TestInfo): Seed {
  const seed = seedForProject(testInfo);
  const now = '2026-07-01T00:00:00Z';
  const itemIds = [seed.artistId, seed.musicVideoId, seed.secondMusicVideoId, seed.songId, seed.imageId].join(', ');
  const artwork = {
    artistThumb: `${seed.artistId.toString(16)}aa`,
    artistFanart: `${seed.artistId.toString(16)}ab`,
    musicVideoThumb: `${seed.musicVideoId.toString(16)}ac`,
    songThumb: `${seed.songId.toString(16)}ad`,
    imageThumb: `${seed.imageId.toString(16)}ae`,
  };

  Object.values(artwork).forEach(writeArtworkFixture);

  sqlite(`
PRAGMA foreign_keys=OFF;
DELETE FROM "PlaylistItem" WHERE "PlaylistId" = ${seed.playlistId} OR "MediaItemId" IN (${itemIds});
DELETE FROM "Playlist" WHERE "Id" = ${seed.playlistId};
DELETE FROM "PlaylistGroup" WHERE "Id" = ${seed.playlistGroupId};
DELETE FROM "CollectionItem" WHERE "CollectionId" = ${seed.collectionId} OR "MediaItemId" IN (${itemIds});
DELETE FROM "Collection" WHERE "Id" = ${seed.collectionId};
DELETE FROM "Genre" WHERE "MusicVideoMetadataId" IN (${seed.musicVideoMetadataId}, ${seed.secondMusicVideoMetadataId})
   OR "SongMetadataId" = ${seed.songMetadataId} OR "ImageMetadataId" = ${seed.imageMetadataId};
DELETE FROM "Tag" WHERE "MusicVideoMetadataId" IN (${seed.musicVideoMetadataId}, ${seed.secondMusicVideoMetadataId})
   OR "SongMetadataId" = ${seed.songMetadataId} OR "ImageMetadataId" = ${seed.imageMetadataId};
DELETE FROM "Studio" WHERE "MusicVideoMetadataId" IN (${seed.musicVideoMetadataId}, ${seed.secondMusicVideoMetadataId})
   OR "SongMetadataId" = ${seed.songMetadataId} OR "ImageMetadataId" = ${seed.imageMetadataId};
DELETE FROM "MusicLabel" WHERE "MusicVideoMetadataId" IN (${seed.musicVideoMetadataId}, ${seed.secondMusicVideoMetadataId})
   OR "SongMetadataId" = ${seed.songMetadataId} OR "ImageMetadataId" = ${seed.imageMetadataId};
DELETE FROM "MetadataLanguage" WHERE "MusicVideoMetadataId" IN (${seed.musicVideoMetadataId}, ${seed.secondMusicVideoMetadataId})
   OR "SongMetadataId" = ${seed.songMetadataId} OR "ImageMetadataId" = ${seed.imageMetadataId};
DELETE FROM "Artwork" WHERE "ArtistMetadataId" = ${seed.artistMetadataId}
   OR "MusicVideoMetadataId" = ${seed.musicVideoMetadataId}
   OR "SongMetadataId" = ${seed.songMetadataId}
   OR "ImageMetadataId" = ${seed.imageMetadataId};
DELETE FROM "MediaStream" WHERE "MediaVersionId" IN (
  SELECT "Id" FROM "MediaVersion" WHERE "MusicVideoId" IN (${seed.musicVideoId}, ${seed.secondMusicVideoId})
);
DELETE FROM "MediaVersion" WHERE "MusicVideoId" IN (${seed.musicVideoId}, ${seed.secondMusicVideoId});
DELETE FROM "MusicVideoMetadata" WHERE "Id" IN (${seed.musicVideoMetadataId}, ${seed.secondMusicVideoMetadataId});
DELETE FROM "MusicVideo" WHERE "Id" IN (${seed.musicVideoId}, ${seed.secondMusicVideoId});
DELETE FROM "SongMetadata" WHERE "Id" = ${seed.songMetadataId};
DELETE FROM "Song" WHERE "Id" = ${seed.songId};
DELETE FROM "ImageMetadata" WHERE "Id" = ${seed.imageMetadataId};
DELETE FROM "Image" WHERE "Id" = ${seed.imageId};
DELETE FROM "ArtistMetadata" WHERE "Id" = ${seed.artistMetadataId};
DELETE FROM "Artist" WHERE "Id" = ${seed.artistId};
DELETE FROM "MediaItem" WHERE "Id" IN (${itemIds});
DELETE FROM "LibraryPath" WHERE "Id" = ${seed.libraryPathId};
DELETE FROM "LocalLibrary" WHERE "Id" = ${seed.libraryId};
DELETE FROM "Library" WHERE "Id" = ${seed.libraryId};
DELETE FROM "LocalMediaSource" WHERE "Id" = ${seed.mediaSourceId};
DELETE FROM "MediaSource" WHERE "Id" = ${seed.mediaSourceId};

INSERT INTO "Collection" ("Id", "Name", "UseCustomPlaybackOrder")
  VALUES (${seed.collectionId}, '${sqlEscape(seed.collectionName)}', 0);
INSERT INTO "PlaylistGroup" ("Id", "Name", "IsSystem")
  VALUES (${seed.playlistGroupId}, '${sqlEscape(seed.playlistGroupName)}', 0);
INSERT INTO "Playlist" ("Id", "Name", "PlaylistGroupId", "IsSystem")
  VALUES (${seed.playlistId}, '${sqlEscape(seed.playlistName)}', ${seed.playlistGroupId}, 0);

INSERT INTO "MediaSource" ("Id") VALUES (${seed.mediaSourceId});
INSERT INTO "LocalMediaSource" ("Id") VALUES (${seed.mediaSourceId});
INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId")
  VALUES (${seed.libraryId}, 'E2E Browser Actions', 4, ${seed.mediaSourceId});
INSERT INTO "LocalLibrary" ("Id") VALUES (${seed.libraryId});
INSERT INTO "LibraryPath" ("Id", "Path", "LibraryId")
  VALUES (${seed.libraryPathId}, '/e2e/media-browser-actions/${testInfo.project.name}', ${seed.libraryId});

INSERT INTO "MediaItem" ("Id", "LibraryPathId", "State", "ContentKind", "SubKind", "ParentMediaItemId")
  VALUES
  (${seed.artistId}, ${seed.libraryPathId}, 0, 0, NULL, NULL),
  (${seed.musicVideoId}, ${seed.libraryPathId}, 0, 0, NULL, NULL),
  (${seed.secondMusicVideoId}, ${seed.libraryPathId}, 0, 0, NULL, NULL),
  (${seed.songId}, ${seed.libraryPathId}, 0, 0, NULL, NULL),
  (${seed.imageId}, ${seed.libraryPathId}, 0, 0, NULL, NULL);

INSERT INTO "Artist" ("Id") VALUES (${seed.artistId});
INSERT INTO "ArtistMetadata" (
  "Id", "ArtistId", "MetadataKind", "Title", "SortTitle", "Biography", "DateAdded", "DateUpdated"
) VALUES (
  ${seed.artistMetadataId}, ${seed.artistId}, 0, '${sqlEscape(seed.artistTitle)}',
  '${sqlEscape(seed.artistTitle.toLowerCase())}', 'Artist detail action proof.', '${now}', '${now}'
);

INSERT INTO "MusicVideo" ("Id", "ArtistId")
  VALUES (${seed.musicVideoId}, ${seed.artistId}), (${seed.secondMusicVideoId}, ${seed.artistId});
INSERT INTO "MusicVideoMetadata" (
  "Id", "MusicVideoId", "MetadataKind", "Title", "SortTitle", "Album", "Plot", "ContentRating", "DateAdded", "DateUpdated"
) VALUES (
  ${seed.musicVideoMetadataId}, ${seed.musicVideoId}, 0, '${sqlEscape(seed.musicVideoTitle)}',
  '${sqlEscape(seed.musicVideoTitle.toLowerCase())}', 'Browser Proof', 'Music-video artwork proof.',
  'NL:12', '${now}', '${now}'
), (
  ${seed.secondMusicVideoMetadataId}, ${seed.secondMusicVideoId}, 0, '${sqlEscape(seed.secondMusicVideoTitle)}',
  '${sqlEscape(seed.secondMusicVideoTitle.toLowerCase())}', 'Browser Proof', 'Second music-video row.',
  NULL, '${now}', '${now}'
);

INSERT INTO "Song" ("Id") VALUES (${seed.songId});
INSERT INTO "SongMetadata" (
  "Id", "SongId", "MetadataKind", "Title", "SortTitle", "Album", "Artists", "ContentRating", "DateAdded", "DateUpdated"
) VALUES (
  ${seed.songMetadataId}, ${seed.songId}, 0, '${sqlEscape(seed.songTitle)}',
  '${sqlEscape(seed.songTitle.toLowerCase())}', 'Browser Proof', '${sqlEscape(seed.artistTitle)}',
  'US:PG', '${now}', '${now}'
);

INSERT INTO "Image" ("Id") VALUES (${seed.imageId});
INSERT INTO "ImageMetadata" (
  "Id", "ImageId", "MetadataKind", "Title", "SortTitle", "ReleaseDate", "ContentRating", "DateAdded", "DateUpdated"
) VALUES (
  ${seed.imageMetadataId}, ${seed.imageId}, 0, '${sqlEscape(seed.imageTitle)}',
  '${sqlEscape(seed.imageTitle.toLowerCase())}', '2026-07-01', 'PEGI:3', '${now}', '${now}'
);

INSERT INTO "Genre" ("MusicVideoMetadataId", "Name")
  VALUES (${seed.musicVideoMetadataId}, 'Concert');
INSERT INTO "Tag" ("MusicVideoMetadataId", "Name")
  VALUES (${seed.musicVideoMetadataId}, 'Live Show');
INSERT INTO "Studio" ("MusicVideoMetadataId", "Name")
  VALUES (${seed.musicVideoMetadataId}, 'E2E Studio');
INSERT INTO "MusicLabel" ("MusicVideoMetadataId", "Name")
  VALUES (${seed.musicVideoMetadataId}, 'E2E Label');
INSERT INTO "MetadataLanguage" ("MusicVideoMetadataId", "Code")
  VALUES (${seed.musicVideoMetadataId}, 'nld');
INSERT INTO "CollectionItem" ("CollectionId", "MediaItemId", "CustomIndex")
  VALUES (${seed.collectionId}, ${seed.imageId}, 0);

INSERT INTO "Artwork" (
  "ArtistMetadataId", "ArtworkKind", "Path", "DateAdded", "DateUpdated"
) VALUES
  (${seed.artistMetadataId}, 1, '${artwork.artistThumb}', '${now}', '${now}'),
  (${seed.artistMetadataId}, 3, '${artwork.artistFanart}', '${now}', '${now}');
INSERT INTO "Artwork" (
  "MusicVideoMetadataId", "ArtworkKind", "Path", "DateAdded", "DateUpdated"
) VALUES (${seed.musicVideoMetadataId}, 1, '${artwork.musicVideoThumb}', '${now}', '${now}');
INSERT INTO "Artwork" (
  "SongMetadataId", "ArtworkKind", "Path", "DateAdded", "DateUpdated"
) VALUES (${seed.songMetadataId}, 1, '${artwork.songThumb}', '${now}', '${now}');
INSERT INTO "Artwork" (
  "ImageMetadataId", "ArtworkKind", "Path", "DateAdded", "DateUpdated"
) VALUES (${seed.imageMetadataId}, 1, '${artwork.imageThumb}', '${now}', '${now}');
PRAGMA foreign_keys=ON;
`);

  return seed;
}

function isBenignAbortError(text: string): boolean {
  return text.includes('AbortError') && text.toLowerCase().includes('operation was aborted');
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
  const response = await page.goto(route);
  expect(response?.status(), `GET ${route}`).toBe(200);
  await expect(page.locator('[data-not-found]')).toHaveCount(0);
  await waitForHydration(page);
}

async function expectLoadedImage(locator: Locator): Promise<void> {
  await expect(locator).toBeVisible();
  await expect
    .poll(
      () =>
        locator.evaluate(
          (element) =>
            element instanceof HTMLImageElement && element.complete && element.naturalWidth > 0,
        ),
      { timeout: 10_000 },
    )
    .toBe(true);
}

function dialogWithHeading(page: Page, heading: RegExp | string): Locator {
  return page
    .locator('div[class*="panel"]')
    .filter({ has: page.getByRole('heading', { name: heading }) })
    .last();
}

async function chooseExistingCollection(page: Page, seed: Seed): Promise<void> {
  const dialog = dialogWithHeading(page, /^add to collection$/i);
  await expect(dialog).toBeVisible();
  await expect(dialog.locator('select').first()).toContainText(seed.collectionName);
  await dialog.locator('select').first().selectOption({ label: seed.collectionName });
  await dialog.getByRole('button', { name: /^add to collection$/i }).click();
}

async function chooseExistingPlaylist(page: Page, seed: Seed): Promise<void> {
  const dialog = dialogWithHeading(page, /^add to playlist$/i);
  await expect(dialog).toBeVisible();
  await expect(dialog.locator('select').first()).toContainText(seed.playlistGroupName);
  await dialog.locator('select').first().selectOption({ label: seed.playlistGroupName });
  await expect(dialog.locator('select').nth(1)).toContainText(seed.playlistName);
  await dialog.locator('select').nth(1).selectOption({ label: seed.playlistName });
  await dialog.getByRole('button', { name: /^add to playlist$/i }).click();
}

async function expectStayInContextSuccess(
  page: Page,
  urlPattern: RegExp,
  linkName: RegExp,
  href: string,
): Promise<void> {
  // Stay-in-context add flows keep the current page and surface the explicit
  // navigation path as a toast action link instead of redirecting.
  await expect(page).toHaveURL(urlPattern);
  const link = page.getByRole('link', { name: linkName }).last();
  await expect(link).toBeVisible();
  await expect(link).toHaveAttribute('href', href);
  const layout = await link.evaluate((element) => {
    const toast = element.closest('[data-toast-id]');
    const message = toast?.querySelector('[class*="toast-text"]');
    if (!toast || !message) {
      return null;
    }
    const linkRect = element.getBoundingClientRect();
    const messageRect = message.getBoundingClientRect();
    return {
      display: window.getComputedStyle(element).display,
      inToast: true,
      verticallyInline:
        linkRect.bottom >= messageRect.top &&
        linkRect.top <= messageRect.bottom,
    };
  });
  expect(layout).toEqual({
    // Flex items are blockified by the flex formatting context, so an
    // authored `inline-flex` action reports `flex` as its computed display.
    display: 'flex',
    inToast: true,
    verticallyInline: true,
  });
}

async function expectSelectAllRightAligned(page: Page): Promise<void> {
  const metrics = await page.locator('main').evaluate((main) => {
    const buttons = Array.from(main.querySelectorAll('button'));
    const selectAll = buttons.find((button) => button.textContent?.includes('Select All'));
    const heading = main.querySelector('h1');
    if (!selectAll || !heading) {
      return null;
    }
    const selectAllBox = selectAll.getBoundingClientRect();
    const headingBox = heading.getBoundingClientRect();
    const mainBox = main.getBoundingClientRect();
    return {
      headingRight: headingBox.right,
      mainLeft: mainBox.left,
      mainWidth: mainBox.width,
      selectAllLeft: selectAllBox.left,
    };
  });
  expect(metrics).not.toBeNull();
  expect(metrics?.selectAllLeft).toBeGreaterThan(metrics?.headingRight ?? 0);
  expect(metrics?.selectAllLeft).toBeGreaterThan(
    (metrics?.mainLeft ?? 0) + (metrics?.mainWidth ?? 0) * 0.55,
  );
}

test.describe('media browser action parity', () => {
  test.skip(!dbPath, 'E2E_DB_PATH or ERSATZRS_DB_PATH is required to seed media-browser rows');

  for (const javaScriptEnabled of [true, false]) {
    test.describe(`image folders with JS ${javaScriptEnabled}`, () => {
      test.use({ javaScriptEnabled });
      test('save and clear a folder duration', async ({ page }, testInfo) => {
        const id = projectBase(testInfo) + (javaScriptEnabled ? 70 : 71);
        const folder = `/e2e/stills-${id}`;
        sqlite(`
          PRAGMA foreign_keys = ON;
          INSERT INTO "MediaSource" ("Id") VALUES (${id});
          INSERT INTO "LocalMediaSource" ("Id") VALUES (${id});
          INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId")
            VALUES (${id}, 'E2E stills ${id}', 6, ${id});
          INSERT INTO "LocalLibrary" ("Id") VALUES (${id});
          INSERT INTO "LibraryPath" ("Id", "Path", "LibraryId") VALUES (${id}, '${folder}', ${id});
          INSERT INTO "LibraryFolder" ("Id", "Path", "LibraryPathId") VALUES (${id}, '${folder}', ${id});
        `);
        try {
          await forceEnglish(page);
          await page.goto('/media/images');
          if (javaScriptEnabled) await waitForHydration(page);
          await page.getByText('Image folder durations', { exact: true }).click();
          const form = page.locator(`#image-folder-${id}`);
          await expect(form).toContainText(folder);
          const input = form.getByRole('spinbutton');
          for (const value of ['3.25', '']) {
            await input.fill(value);
            await Promise.all([
              page.waitForEvent('load'),
              form.getByRole('button', { name: 'Save' }).click(),
            ]);
            await expect(page.getByText('Image duration saved.', { exact: true })).toBeVisible();
            await expect(input).toHaveValue(value);
            expect(sqlite(`SELECT "DurationSeconds" FROM "ImageFolderDuration" WHERE "LibraryFolderId" = ${id};`)).toBe(value);
          }
        } finally {
          sqlite(`PRAGMA foreign_keys = ON;
            DELETE FROM "LibraryFolder" WHERE "Id" = ${id};
            DELETE FROM "LibraryPath" WHERE "Id" = ${id};
            DELETE FROM "Library" WHERE "Id" = ${id};
            DELETE FROM "MediaSource" WHERE "Id" = ${id};`);
        }
      });
    });
  }

  test('songs and images expose movie-browser style selection and item actions', async ({
    page,
  }, testInfo) => {
    const runtimeErrors = watchRuntimeErrors(page);
    const seed = seedMediaBrowserActions(testInfo);
    await forceEnglish(page);

    await gotoHydrated(page, `/media/music/songs?query=${encodeURIComponent(seed.songTitle)}`);
    await expect(page.getByRole('heading', { name: 'Songs' })).toBeVisible();
    await expect(page.getByText(seed.songTitle)).toBeVisible();
    // With JavaScript the page size applies on selection; Apply is the no-JS fallback.
    await expect(page.getByRole('button', { name: 'Apply' })).toBeHidden();
    await page.getByRole('combobox', { name: 'Rows per page' }).selectOption('25');
    await expect(page).toHaveURL(/page_size=25/);
    await waitForHydration(page);
    await expect(page.getByText(seed.songTitle)).toBeVisible();
    await page.getByRole('combobox', { name: 'Rows per page' }).selectOption('0');
    await expect(page).toHaveURL(/page_size=0/);
    await waitForHydration(page);
    await expect(page.getByRole('combobox', { name: 'Rows per page' })).toHaveValue('0');
    await expect(page.getByText(seed.songTitle)).toBeVisible();
    await expect(page.locator('[data-pagination]').first()).toContainText('1 of 1');
    await gotoHydrated(page, '/media/movies');
    await expect(page.getByRole('combobox', { name: 'Rows per page' })).toHaveValue('50');
    await gotoHydrated(page, '/media/music/songs?page_size=10');
    await expect(page.getByRole('combobox', { name: 'Rows per page' })).toHaveValue('10');
    await gotoHydrated(page, `/media/music/songs?query=${encodeURIComponent(seed.songTitle)}`);
    await expect(page.getByRole('combobox', { name: 'Rows per page' })).toHaveValue('0');
    await expectSelectAllRightAligned(page);
    await page.getByRole('button', { name: /item actions/i }).first().click();
    await expect(page.getByRole('menuitem', { name: /^add to collection$/i })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: /^show media info$/i })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: /^troubleshoot playback$/i })).toHaveAttribute(
      'href',
      `/system/troubleshooting/playback?mediaItem=${seed.songId}`,
    );
    await page.getByRole('menuitem', { name: /^add to collection$/i }).click();
    await chooseExistingCollection(page, seed);
    await expectStayInContextSuccess(
      page,
      /\/media\/music\/songs\?query=/,
      /^view collection$/i,
      `/media/collections/${seed.collectionId}`,
    );
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "CollectionItem"
WHERE "CollectionId" = ${seed.collectionId} AND "MediaItemId" = ${seed.songId};
`)).toBe('1');

    await gotoHydrated(page, `/media/music/songs?query=${encodeURIComponent(seed.songTitle)}`);
    await page.locator('main input[type="checkbox"]').first().check({ force: true });
    await expect(page.locator('main [class*="selection-count"]')).toHaveText(/1 item selected/i);
    await page.getByRole('button', { name: /add to playlist/i }).click();
    await chooseExistingPlaylist(page, seed);
    await expectStayInContextSuccess(
      page,
      /\/media\/music\/songs\?query=/,
      /^view playlist$/i,
      `/media/playlists/${seed.playlistId}`,
    );
    await expect.poll(() => sqlite(`
SELECT "CollectionType" FROM "PlaylistItem"
WHERE "PlaylistId" = ${seed.playlistId} AND "MediaItemId" = ${seed.songId}
ORDER BY "Id" DESC LIMIT 1;
`)).toBe('50');

    // Bulk Add To Collection from the selection toolbar also keeps context.
    await page.locator('main input[type="checkbox"]').first().check({ force: true });
    await expect(page.locator('main [class*="selection-count"]')).toHaveText(/1 item selected/i);
    await page.getByRole('button', { name: /add to collection/i }).click();
    await chooseExistingCollection(page, seed);
    await expectStayInContextSuccess(
      page,
      /\/media\/music\/songs\?query=/,
      /^view collection$/i,
      `/media/collections/${seed.collectionId}`,
    );

    await gotoHydrated(page, `/media/browser/images?query=${encodeURIComponent(seed.imageTitle)}`);
    await expect(page.getByRole('heading', { name: 'Images' })).toBeVisible();
    await expect(page.getByText(seed.imageTitle)).toBeVisible();
    await expectSelectAllRightAligned(page);
    await page.getByRole('button', { name: /item actions/i }).first().click();
    await expect(page.getByRole('menuitem', { name: /^add to collection$/i })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: /^show media info$/i })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: /^troubleshoot playback$/i })).toHaveAttribute(
      'href',
      `/system/troubleshooting/playback?mediaItem=${seed.imageId}`,
    );
    await page.locator('main input[type="checkbox"]').first().check({ force: true });
    await expect(page.locator('main [class*="selection-count"]')).toHaveText(/1 item selected/i);
    await page.getByRole('button', { name: /add to playlist/i }).click();
    await chooseExistingPlaylist(page, seed);
    await expect.poll(() => sqlite(`
SELECT "CollectionType" FROM "PlaylistItem"
WHERE "PlaylistId" = ${seed.playlistId} AND "MediaItemId" = ${seed.imageId}
ORDER BY "Id" DESC LIMIT 1;
`)).toBe('60');

    expect(runtimeErrors).toEqual([]);
  });

  test('uniform facet detail routes are reachable from browsers, search, collections, and artists', async ({
    page,
  }, testInfo) => {
    const runtimeErrors = watchRuntimeErrors(page);
    const seed = seedMediaBrowserActions(testInfo);
    sqlite(`
INSERT INTO "MediaVersion" ("Id", "MusicVideoId", "DateAdded", "DateUpdated", "Duration", "Height", "Width", "VideoScanKind")
VALUES (${seed.musicVideoId}, ${seed.musicVideoId}, '2026-09-28', '2026-09-28', '00:00:01', 64, 64, 0);
INSERT INTO "MediaStream" ("Index", "MediaVersionId", "MediaStreamKind", "Channels", "Default", "Forced", "DolbyVisionProfile", "MaxCll", "Rotation")
VALUES (0, ${seed.musicVideoId}, 1, 0, 1, 0, 8, 1000, 270),
       (1, ${seed.musicVideoId}, 2, 2, 1, 0, NULL, NULL, NULL);
`);

    await forceEnglish(page);

    await gotoHydrated(page, `/media/music/videos?query=${encodeURIComponent(seed.musicVideoTitle)}`);
    await page.getByRole('link', { name: seed.musicVideoTitle }).first().click();
    await expect(page).toHaveURL(new RegExp(`/media/music/videos/${seed.musicVideoId}$`));
    await expect(page.getByRole('heading', { name: seed.musicVideoTitle })).toBeVisible();
    await expect(page.getByRole('button', { name: /^add to collection$/i })).toBeVisible();
    await expect(page.getByRole('button', { name: /^add to playlist$/i })).toBeVisible();
    await expect(page.getByRole('button', { name: /^show media info$/i })).toBeVisible();
    await expect(page.locator('[data-faceted-detail-hydrated="true"]')).toBeVisible();
    await page.getByRole('button', { name: /^add to collection$/i }).click();
    await chooseExistingCollection(page, seed);
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "CollectionItem"
WHERE "CollectionId" = ${seed.collectionId} AND "MediaItemId" = ${seed.musicVideoId};
`)).toBe('1');
    await page.getByRole('button', { name: /^add to playlist$/i }).click();
    await chooseExistingPlaylist(page, seed);
    await expect.poll(() => sqlite(`
SELECT "CollectionType" FROM "PlaylistItem"
WHERE "PlaylistId" = ${seed.playlistId} AND "MediaItemId" = ${seed.musicVideoId}
ORDER BY "Id" DESC LIMIT 1;
`)).toBe('30');
    await page.getByRole('button', { name: /^show media info$/i }).click();
    const mediaInfoHeading = page.getByRole('heading', {
      name: seed.musicVideoTitle,
      level: 2,
    });
    await expect(mediaInfoHeading).toBeVisible();
    const mediaInfo = mediaInfoHeading.locator('..');
    await expect(mediaInfo.locator('pre')).toContainText(seed.musicVideoTitle);
    const infoJson = JSON.parse(await mediaInfo.locator('pre').innerText());
    expect(infoJson.Streams[0].DvProfile).toBe(8);
    expect(infoJson.Streams[0].HasHdr10Metadata).toBe(true);
    expect(infoJson.Streams[0].Rotation).toBe(270);
    expect(infoJson.Streams[1]).not.toHaveProperty('Rotation');
    await page.screenshot({ path: testInfo.outputPath('media-info-rotation.png'), fullPage: true });
    expect(infoJson.Streams[1]).not.toHaveProperty('DvProfile');
    expect(infoJson.Streams[1]).not.toHaveProperty('HasHdr10Metadata');

    await mediaInfo.getByRole('button', { name: /^close$/i }).click();
    await expect(page.getByRole('link', { name: /^troubleshoot playback$/i })).toHaveAttribute(
      'href',
      `/system/troubleshooting/playback?mediaItem=${seed.musicVideoId}`,
    );
    await expect(page.getByRole('link', { name: 'NL:12' })).toHaveAttribute(
      'href',
      '/search?query=content_rating%3A%22NL%3A12%22',
    );
    await expect(page.getByRole('link', { name: 'E2E Label' })).toHaveAttribute(
      'href',
      '/search?query=music_label%3A%22e2e%20label%22',
    );
    await expect(page.getByRole('link', { name: 'Concert' })).toHaveAttribute(
      'href',
      '/search?query=genre%3A%22concert%22',
    );

    await gotoHydrated(page, `/search?query=${encodeURIComponent(seed.musicVideoTitle)}`);
    await page.getByRole('link', { name: seed.musicVideoTitle }).first().click();
    await expect(page).toHaveURL(new RegExp(`/media/music/videos/${seed.musicVideoId}$`));

    await gotoHydrated(page, `/media/music/artists/${seed.artistId}`);
    await page.getByRole('link', { name: seed.musicVideoTitle }).first().click();
    await expect(page).toHaveURL(new RegExp(`/media/music/videos/${seed.musicVideoId}$`));

    await gotoHydrated(page, `/media/music/songs/${seed.songId}`);
    await expect(page.getByRole('heading', { name: seed.songTitle })).toBeVisible();
    await expect(page.getByRole('link', { name: 'US:PG' })).toBeVisible();

    await gotoHydrated(page, `/media/collections/${seed.collectionId}`);
    await page.getByRole('link', { name: seed.imageTitle }).first().click();
    await expect(page).toHaveURL(new RegExp(`/media/browser/images/${seed.imageId}$`));
    await expect(page.getByRole('heading', { name: seed.imageTitle })).toBeVisible();
    await expect(page.getByRole('link', { name: /^troubleshoot playback$/i })).toBeHidden();

    await gotoHydrated(page, `/media/images/${seed.imageId}`);
    await expect(page.getByRole('heading', { name: seed.imageTitle })).toBeVisible();
    expect(runtimeErrors).toEqual([]);
  });

  for (const dark of [false, true]) {
    test(`provider Media Info preserves unknown HDR and refreshed positive evidence (dark ${dark})`, async ({ page }, info) => {
      const runtimeErrors = watchRuntimeErrors(page);
      const seed = seedMediaBrowserActions(info);
      const source = seed.mediaSourceId + 1000;
      const library = source + 1, libraryPath = source + 2, movie = source + 3;
      sqlite(`
        PRAGMA foreign_keys=ON;
        INSERT INTO "MediaSource" ("Id") VALUES (${source});
        INSERT INTO "PlexMediaSource" ("Id","ClientIdentifier") VALUES (${source},'synthetic-hdr-provider');
        INSERT INTO "Library" ("Id","MediaSourceId","Name","MediaKind") VALUES (${library},${source},'Provider HDR fixture',1);
        INSERT INTO "PlexLibrary" ("Id","ShouldSyncItems") VALUES (${library},0);
        INSERT INTO "LibraryPath" ("Id","LibraryId","Path") VALUES (${libraryPath},${library},'provider-only');
        INSERT INTO "MediaItem" ("Id","LibraryPathId","State") VALUES (${movie},${libraryPath},3);
        INSERT INTO "Movie" ("Id") VALUES (${movie});
        INSERT INTO "PlexMovie" ("Id","Key","Etag") VALUES (${movie},'fixture','same');
        INSERT INTO "MovieMetadata" ("Id","MovieId","Title","MetadataKind","DateAdded","DateUpdated")
          VALUES (${movie},${movie},'Provider HDR fixture',0,'2026-10-24','2026-10-24');
        INSERT INTO "MediaVersion" ("Id","MovieId","DateAdded","DateUpdated","Duration","Height","Width","VideoScanKind")
          VALUES (${movie},${movie},'2026-10-24','2026-10-24','00:01:00',180,320,0);
        INSERT INTO "MediaFile" ("Id","MediaVersionId","Path","PathHash") VALUES (${movie},${movie},'provider-only/fixture.mkv','provider-hdr-${info.project.name}-${dark}');
        INSERT INTO "MediaStream" ("MediaVersionId","Index","MediaStreamKind","Codec","ColorTransfer","Channels","Default","Forced")
          VALUES (${movie},0,1,'hevc','smpte2084',0,0,0);
      `);
      try {
        await page.request.post('/admin-api/settings/ui/save', { form: { language: 'en-us', is_dark_mode: String(dark) }, maxRedirects: 0 });
        for (const light of [null, 1000]) {
          sqlite(`UPDATE "MediaStream" SET "MaxCll"=${light === null ? 'NULL' : light} WHERE "MediaVersionId"=${movie};`);
          await gotoHydrated(page, `/media/movies/${movie}`);
          await page.getByRole('button', { name: /^show media info$/i }).click();
          const modal = page.getByRole('heading', { name: 'Provider HDR fixture', level: 2 }).locator('..');
          await expect(modal.locator('pre')).toContainText('smpte2084');
          const body = JSON.parse(await modal.locator('pre').innerText());
          expect(body.LibraryKind).toBe('PlexLibrary');
          if (light === null) {
            expect(body.Streams[0]).not.toHaveProperty('HasHdr10Metadata');
            await page.screenshot({ path: info.outputPath(`provider-hdr-unknown-${dark ? 'dark' : 'light'}.png`), fullPage: true });
          } else expect(body.Streams[0].HasHdr10Metadata).toBe(true);
          await modal.getByRole('button', { name: /^close$/i }).click();
        }
        expect(runtimeErrors).toEqual([]);
      } finally {
        sqlite(`PRAGMA foreign_keys=ON; DELETE FROM "MediaItem" WHERE "Id"=${movie}; DELETE FROM "Library" WHERE "Id"=${library}; DELETE FROM "MediaSource" WHERE "Id"=${source};`);
      }
    });
  }

  test('artist detail collection action and preview images hydrate', async ({ page }, testInfo) => {
    const runtimeErrors = watchRuntimeErrors(page);
    const seed = seedMediaBrowserActions(testInfo);
    await forceEnglish(page);

    await gotoHydrated(page, `/media/music/artists/${seed.artistId}`);
    await expect(page.getByRole('heading', { name: seed.artistTitle })).toBeVisible();
    await expectLoadedImage(page.locator(`img[alt="${seed.artistTitle}"]`).first());
    await expectLoadedImage(page.locator('img[alt="fan art"]').first());
    await expectLoadedImage(
      page.locator(`img[alt="${seed.musicVideoTitle} thumbnail"]`).first(),
    );

    await page.getByRole('button', { name: /^add to collection$/i }).first().click();
    await chooseExistingCollection(page, seed);
    await expectStayInContextSuccess(
      page,
      new RegExp(`/media/music/artists/${seed.artistId}$`),
      /^view collection$/i,
      `/media/collections/${seed.collectionId}`,
    );
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "CollectionItem"
WHERE "CollectionId" = ${seed.collectionId} AND "MediaItemId" = ${seed.artistId};
`)).toBe('1');

    // Music-video multi-select: check both rows and bulk Add To Collection
    // from the shared selection toolbar.
    await expect(page.getByRole('heading', { name: seed.secondMusicVideoTitle })).toBeVisible();
    await page.locator(`#music-video-${seed.musicVideoId} input[type="checkbox"]`).check();
    await page.locator(`#music-video-${seed.secondMusicVideoId} input[type="checkbox"]`).check();
    await expect(page.getByText(/2 items selected/i)).toBeVisible();
    await page.getByRole('button', { name: '+ Add To Collection' }).click();
    await chooseExistingCollection(page, seed);
    await expectStayInContextSuccess(
      page,
      new RegExp(`/media/music/artists/${seed.artistId}$`),
      /^view collection$/i,
      `/media/collections/${seed.collectionId}`,
    );
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "CollectionItem"
WHERE "CollectionId" = ${seed.collectionId}
  AND "MediaItemId" IN (${seed.musicVideoId}, ${seed.secondMusicVideoId});
`)).toBe('2');

    // Bulk Add To Playlist persists both selected music videos with the
    // MusicVideo playlist collection type.
    await page.locator(`#music-video-${seed.musicVideoId} input[type="checkbox"]`).check();
    await page.locator(`#music-video-${seed.secondMusicVideoId} input[type="checkbox"]`).check();
    await expect(page.getByText(/2 items selected/i)).toBeVisible();
    await page.getByRole('button', { name: '+ Add To Playlist' }).click();
    await chooseExistingPlaylist(page, seed);
    await expectStayInContextSuccess(
      page,
      new RegExp(`/media/music/artists/${seed.artistId}$`),
      /^view playlist$/i,
      `/media/playlists/${seed.playlistId}`,
    );
    await expect.poll(() => sqlite(`
SELECT COUNT(*) FROM "PlaylistItem"
WHERE "PlaylistId" = ${seed.playlistId} AND "CollectionType" = 30
  AND "MediaItemId" IN (${seed.musicVideoId}, ${seed.secondMusicVideoId});
`)).toBe('2');

    // Per-row single Add To Collection keeps working alongside multi-select.
    await page
      .locator(`#music-video-${seed.musicVideoId}`)
      .getByRole('button', { name: /^add to collection$/i })
      .click();
    const dialog = dialogWithHeading(page, /^add to collection$/i);
    await expect(dialog.getByText(/add the 1 selected/i)).toBeVisible();
    await dialog.getByRole('button', { name: /^cancel$/i }).click();

    // The explicit navigation path still works from the toast link.
    await page.getByRole('link', { name: /^view collection$/i }).last().click();
    await expect(page).toHaveURL(new RegExp(`/media/collections/${seed.collectionId}$`));

    expect(runtimeErrors).toEqual([]);
  });
});
