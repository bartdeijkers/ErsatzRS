import { expect, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { allowUnknownAddonSources } from './helpers/addon-sources';
import { waitForHydration } from './hydration';
import { test } from './isolated-web-host';

const fixtures = join(process.cwd(), 'tests', 'fixtures');
const provider = join(fixtures, 'channel-package-provider');
const ffmpeg = process.env.ErsatzRS_FFMPEG__PATH ?? process.env.ERSATZRS_FFMPEG__PATH ??
  process.env.FFMPEG_PATH ?? 'ffmpeg';

function packageRevision(revision: 'initial' | 'reduced' | 'returned' | 'partial' | 'unavailable' | 'rotated' | 'repair'): Buffer {
  return execFileSync(process.platform === 'win32' ? 'python' : 'python3', ['-c', `
import io, pathlib, sys, zipfile
root = pathlib.Path(sys.argv[1])
first, second = (root / 'feed.ndjson').read_bytes().splitlines()
missing = b'{"id":"absent","url":"https://unmatched.example.org/private-path"}'
rows = {
    'rotated': [second, first.replace(b'org/1', b'org/rotated').replace(b'Morning news', b'Revised bulletin')],
    'initial': [first, missing, second],
    'repair': [first, b'{"id":"blocked","url":"https://media.example.org/unavailable"}', second],
    'reduced': [second],
    'returned': [second, first],
    'partial': [second, missing.replace(b'"absent"', b'"morning"')],
    'unavailable': [missing.replace(b'"absent"', b'"evening"')],
}[sys.argv[2]]
out = io.BytesIO()
with zipfile.ZipFile(out, 'w') as archive:
    for name in ('channel.json', 'logo.png'):
        archive.write(root / name, name)
    archive.writestr('feed.ndjson', bytes([10]).join(rows))
sys.stdout.buffer.write(out.getvalue())
`, join(fixtures, 'channel-package'), revision]);
}

async function review(page: Page, buffer: Buffer, hydrated = false) {
  await page.goto('/channels?package=upload#channel-package');
  if (hydrated) await waitForHydration(page);
  const form = page.getByTestId('channel-package-upload');
  await form.locator('input[name="package"]').setInputFiles({
    name: 'news.zip', mimeType: 'application/zip', buffer,
  });
  await form.locator('button[type="submit"]').click();
  await expect(page.getByTestId('channel-package-preview')).toContainText('demo.news');
}

function installProvider(db: DatabaseSync, root: string) {
  const installation = join(root, 'provider');
  mkdirSync(installation);
  copyFileSync(join(provider, 'provider.sh'), join(installation, 'provider.sh'));
  const manifest = JSON.parse(readFileSync(join(provider, 'provider.json'), 'utf8'));
  for (const [index, color] of ['red', 'blue'].entries()) {
    execFileSync(ffmpeg, ['-nostdin', '-v', 'error',
      '-f', 'lavfi', '-i', `color=c=${color}:s=320x180:r=25`,
      '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000',
      '-f', 'lavfi', '-i', 'sine=frequency=880:sample_rate=48000',
      '-t', '30', '-map', '0:v', '-map', '1:a', '-map', '2:a',
      '-c:v', 'libx264', '-preset', 'ultrafast', '-threads', '1', '-g', '25',
      '-c:a', 'aac', '-metadata:s:a:0', 'language=eng', '-metadata:s:a:1', 'language=nld',
      '-f', 'mpegts', join(installation, `${index + 1}.ts`)], { timeout: 30_000 });
  }
  // Match the host's ordered content digest over these three flat fixture files.
  const hash = createHash('sha256').update('ersatzrs-addon-content-v1\0');
  for (const name of readdirSync(installation).sort()) {
    for (const bytes of [Buffer.from(name), readFileSync(join(installation, name))]) {
      const length = Buffer.alloc(8);
      length.writeBigUInt64LE(BigInt(bytes.length));
      hash.update(length).update(bytes);
    }
    hash.update(Buffer.from([0]));
  }
  const digest = hash.digest('hex');
  const now = new Date().toISOString();
  const storage = join(root, 'state', manifest.media_list_storage.default_subdirectory);
  mkdirSync(storage);
  db.prepare(`INSERT INTO AddonInstallation
    (AddonId, Version, Enabled, PackageSha256, ContentSha256, ManifestJson, InstallPath, InstalledAt, UpdatedAt)
    VALUES (?, ?, 1, ?, ?, ?, ?, ?, ?)`).run(
    manifest.id, manifest.version, digest, digest, JSON.stringify(manifest), installation, now, now);
  const source = db.prepare('INSERT INTO MediaSource DEFAULT VALUES').run().lastInsertRowid;
  db.prepare('INSERT INTO LocalMediaSource (Id) VALUES (?)').run(source);
  db.prepare(`INSERT INTO AddonMediaSource (AddonId, MediaSourceId, Name, RootPath)
    VALUES (?, ?, ?, ?)`).run(manifest.id, source, manifest.media_list_storage.source_name, storage);
  db.exec(`INSERT INTO ConfigElement ("Key", "Value") VALUES ('playout.days_to_build', '1')
    ON CONFLICT("Key") DO UPDATE SET "Value"='1'`);
  for (const bound of ['minimum', 'maximum']) {
    db.prepare(`INSERT INTO ConfigElement ("Key", "Value") VALUES (?, '1')
      ON CONFLICT("Key") DO UPDATE SET "Value"='1'`).run(`addons.detail_wait.${bound}_seconds`);
  }
}

// Restrict failure evidence to state, numeric identities and machine codes.
function progress(db: DatabaseSync) {
  return {
    job: db.prepare('SELECT Phase, Attempts, Issue FROM ChannelPackageJob').all(),
    rows: db.prepare('SELECT Position, Resolved, Issue FROM ChannelPackageProgramme ORDER BY Position').all(),
    publications: db.prepare(`SELECT c.AddonMediaListId, c.Issue, p.Phase, p.OriginalFailureCode,
      o.State, o.DiagnosticCode, s.State AS ScanState, s.DiagnosticCode AS ScanCode
      FROM ChannelPackageList c LEFT JOIN AddonMediaListPublicationJob p ON p.AddonMediaListId=c.AddonMediaListId
      LEFT JOIN ManagedLibraryOperation o ON o.Id=p.OperationId
      LEFT JOIN ManagedLibraryOperation s ON s.Id=p.ChildScanOperationId`).all(),
  };
}

function decodeChannel(baseURL: string, number: string) {
  // Decode the actual IPTV output. Error slates and black frames fail this check.
  const rgb = execFileSync(ffmpeg, ['-nostdin', '-v', 'error', '-i',
    `${baseURL}/iptv/channel/${encodeURIComponent(number)}.ts?mode=ts`,
    '-map', '0:v:0', '-frames:v', '1', '-vf', 'scale=1:1', '-pix_fmt', 'rgb24',
    '-f', 'rawvideo', 'pipe:1', '-map', '0:a:0', '-t', '1', '-f', 'null', '-'],
  { timeout: 60_000 });
  expect(rgb.length).toBe(3);
  const [red, green, blue] = rgb;
  expect(green).toBeLessThan(80);
  expect(Math.max(red, blue)).toBeGreaterThan(175);
  expect(Math.min(red, blue)).toBeLessThan(80);
}

test.use({ offlineHostHttps: true });

test('confirmed package publishes scanned programmes in feed order and serves decoded television',
  async ({ browser, isolatedWebHost }) => {
    test.skip(process.platform === 'win32', 'Fixture add-on uses a POSIX shell entry point');
    test.setTimeout(300_000);
    const { baseURL, databasePath } = isolatedWebHost;
    const context = await browser.newContext({ baseURL });
    const db = new DatabaseSync(databasePath);
    try {
      db.exec('PRAGMA busy_timeout=5000');
      installProvider(db, dirname(databasePath));
      const page = await context.newPage();
      await page.goto('/settings/addons?view=sources');
      await allowUnknownAddonSources(page);
      await review(page, packageRevision('initial'), true);
      await page.getByTestId('channel-package-confirm').click();
      await expect(page.getByTestId('channel-package-created')).toBeVisible();

      // Simulate local preferences saved during discovery. No media, list,
      // schedule, playout or channel activation is inserted by the test.
      const channel = db.prepare(`SELECT c.Id, c.Number FROM Channel c JOIN ChannelPackage p
        ON p.ChannelId=c.Id WHERE p.PackageId='demo.news'`).get()!;
      db.prepare(`UPDATE Channel SET PreferredAudioLanguageCode='nld', PreferredSubtitleLanguageCode='fra'
        WHERE Id=?`).run(channel.Id);
      const state = db.prepare('SELECT Phase, Issue FROM ChannelPackageJob WHERE ChannelId=?');
      await expect.poll(() => state.get(channel.Id)?.Phase,
        { timeout: 180_000, intervals: [500, 1000] }).toMatch(/^(failed|ready)$/);
      expect(state.get(channel.Id)).toMatchObject({ Phase: 'ready' });
      expect(db.prepare(`SELECT IsEnabled, ShowInEpg, PreferredAudioLanguageCode, PreferredSubtitleLanguageCode
        FROM Channel WHERE Id=?`).get(channel.Id)).toEqual({
        IsEnabled: 1, ShowInEpg: 1, PreferredAudioLanguageCode: 'nld', PreferredSubtitleLanguageCode: 'fra',
      });
      expect(db.prepare(`SELECT ItemId, ProviderId, Issue FROM ChannelPackageProgramme
        WHERE ChannelId=? ORDER BY Position`).all(channel.Id)).toEqual([
        { ItemId: 'morning', ProviderId: 'source-1', Issue: null },
        { ItemId: 'absent', ProviderId: null, Issue: 'no-provider' },
        { ItemId: 'evening', ProviderId: 'source-2', Issue: null },
      ]);
      const slots = db.prepare(`SELECT m.Title, m.Plot, m.Year FROM Playout p
        JOIN PlayoutItem i ON i.PlayoutId=p.Id JOIN RemoteStreamMetadata m ON m.RemoteStreamId=i.MediaItemId
        WHERE p.ChannelId=? ORDER BY i.Start, i.Id LIMIT 2`).all(channel.Id);
      expect(slots).toEqual([
        { Title: 'Morning news', Plot: 'Details 1', Year: 2024 },
        { Title: 'Station 2', Plot: 'Details 2', Year: 2024 },
      ]);
      await page.goto(`/channels/${channel.Id}`);
      await expect(page.locator('input[name="is_enabled"]')).toBeChecked();
      const refresh = await page.request.post('/admin-api/system/health/refresh');
      expect(refresh.ok()).toBe(true);
      await page.goto('/system/health');
      const health = page.locator('tr[data-status]').filter({ hasText: 'Channel programming' });
      await expect(health).toHaveAttribute('data-status', 'Warning');
      await expect(health.locator('a')).toHaveAttribute('href', `/channels?package=items-${channel.Id}#channel-package`);
      await expect(health).not.toContainText('private-path');
      decodeChannel(baseURL, String(channel.Number));
      await isolatedWebHost.restart();
      expect(state.get(channel.Id)).toMatchObject({ Phase: 'ready' });
      expect(db.prepare('SELECT COUNT(*) AS entries FROM Playout WHERE ChannelId=?')
        .get(channel.Id)).toEqual({ entries: 1 });
      decodeChannel(baseURL, String(channel.Number));
    } catch (error) {
      await test.info().attach('channel-package-progress', {
        body: JSON.stringify(progress(db)), contentType: 'application/json',
      });
      throw error;
    } finally {
      db.close();
      await context.close();
    }
  });

const manageUrl = '/channels?package=manage#channel-package';

function publication(db: DatabaseSync) {
  return db.prepare(`SELECT p.ChannelId, p.Sha256, p.Revision, p.RefreshAt, j.Phase, j.Issue
    FROM ChannelPackage p JOIN ChannelPackageJob j ON j.ChannelId=p.ChannelId
    WHERE p.PackageId='demo.news'`).get()!;
}

async function settled(db: DatabaseSync, phase: 'failed' | 'ready', previous = 0) {
  await expect.poll(() => {
    const row = publication(db);
    return Number(row.Revision) > previous ? row.Phase : 'unchanged';
  }, { timeout: 180_000, intervals: [500, 1000] }).toMatch(/^(failed|ready)$/);
  expect(publication(db)).toMatchObject({ Phase: phase });
  return publication(db);
}

async function initialImport(page: Page) {
  await page.goto('/settings/addons?view=sources');
  await allowUnknownAddonSources(page);
  await review(page, packageRevision('initial'));
  await page.getByTestId('channel-package-confirm').click();
  await expect(page.getByTestId('channel-package-created')).toBeVisible();
}

async function replace(page: Page, db: DatabaseSync, revision: 'reduced' | 'returned' | 'partial' | 'unavailable' | 'rotated') {
  const prior = publication(db);
  const buffer = packageRevision(revision);
  await review(page, buffer);
  await expect(page.getByTestId('channel-package-replacement')).toContainText('Local news');
  expect(publication(db)).toEqual(prior);
  await page.getByTestId('channel-package-confirm').click();
  await expect(page.getByTestId('channel-package-replaced')).toBeVisible();
  const failed = revision === 'unavailable' || revision === 'partial';
  const after = await settled(db, failed ? 'failed' : 'ready', Number(prior.Revision));
  expect(after.ChannelId).toBe(prior.ChannelId);
  expect(after.Sha256).toBe(failed ? prior.Sha256 : createHash('sha256').update(buffer).digest('hex'));
  if (failed) expect(after.Issue).toBe(revision === 'partial' ? 'replacement_partial_snapshot' : 'replacement_no_playable_items');
}

test('confirmed replacements retain operator choices, missing slots and live media across failure and detach',
  async ({ browser, isolatedWebHost }) => {
    test.skip(process.platform === 'win32', 'Fixture add-on uses a POSIX shell entry point');
    test.setTimeout(360_000);
    const { baseURL, databasePath } = isolatedWebHost;
    const context = await browser.newContext({ baseURL, javaScriptEnabled: false });
    const db = new DatabaseSync(databasePath);
    try {
      db.exec('PRAGMA busy_timeout=5000');
      installProvider(db, dirname(databasePath));
      const page = await context.newPage();
      await initialImport(page);
      const initial = await settled(db, 'ready');
      const id = Number(initial.ChannelId);
      const { PlaylistId } = db.prepare('SELECT PlaylistId FROM ChannelPackagePlayout WHERE ChannelId=?').get(id)!;
      const slots = () => db.prepare(`SELECT Id, MediaItemId, PreferredAudioLanguageCode
        FROM PlaylistItem WHERE PlaylistId=? ORDER BY "Index"`).all(PlaylistId);
      const media = () => db.prepare(`SELECT r.Id, r.ProviderId FROM RemoteStream r
        JOIN MediaItem m ON m.Id=r.Id WHERE r.AddonId=? ORDER BY r.ProviderId`)
        .all('org.ersatzrs.addon.package-fixture');
      const identity = () => db.prepare(`SELECT c.Name,c.Number,c.IsEnabled,c.ShowInEpg,c.PreferredAudioLanguageCode,
        c.PreferredSubtitleLanguageCode,p.Id,p.ProgramScheduleId,a.Path FROM Channel c
        JOIN Playout p ON p.ChannelId=c.Id JOIN Artwork a ON a.ChannelId=c.Id AND a.ArtworkKind=2
        WHERE c.Id=?`).get(id);
      // These edits are independent of the publisher's new ZIP.
      db.prepare(`UPDATE Channel SET Name='Local news', PreferredAudioLanguageCode='nld',
        PreferredSubtitleLanguageCode='fra' WHERE Id=?`).run(id);
      db.prepare(`UPDATE PlaylistItem SET PreferredAudioLanguageCode='deu'
        WHERE PlaylistId=? AND Id=?`).run(PlaylistId, slots()[0].Id);
      const saved = identity();
      expect(saved).toMatchObject({ Name: 'Local news', IsEnabled: 1, ShowInEpg: 1 });
      const streams = media();
      expect(streams).toHaveLength(2);
      const [morning, evening] = slots();
      expect(morning.PreferredAudioLanguageCode).toBe('deu');

      await review(page, packageRevision('reduced'));
      await expect(page.getByTestId('channel-package-replacement')).toBeVisible();
      await page.getByTestId('channel-package-cancel').click();
      await expect(page.getByTestId('channel-package-preview')).toHaveCount(0);
      expect(publication(db)).toEqual(initial);
      await replace(page, db, 'reduced');
      expect(slots()).toEqual([evening]);
      expect(media()).toEqual(streams);
      const item = db.prepare('SELECT Active,MediaItemId FROM ChannelPackageItem WHERE ChannelId=? AND ItemId=?');
      expect(item.get(id, 'morning')).toEqual({ Active: 0, MediaItemId: morning.MediaItemId });
      await isolatedWebHost.restart();
      await replace(page, db, 'returned');
      expect(item.get(id, 'morning')).toEqual({ Active: 1, MediaItemId: morning.MediaItemId });
      expect(slots()).toEqual([evening, morning]);
      expect(media()).toEqual(streams);
      expect(identity()).toEqual(saved);

      await replace(page, db, 'partial');
      expect(slots()).toEqual([evening, morning]);
      await replace(page, db, 'unavailable');
      expect(slots()).toEqual([evening, morning]);
      expect(identity()).toEqual(saved);
      expect(media()).toEqual(streams);
      const refreshed = await page.request.post('/admin-api/system/health/refresh');
      expect(refreshed.ok()).toBe(true);
      await page.goto('/system/health');
      const warning = page.locator('tr[data-status]').filter({ hasText: 'Channel programming' });
      await expect(warning).toHaveAttribute('data-status', 'Warning');
      await expect(warning).not.toContainText('private-path');

      await replace(page, db, 'rotated');
      expect(slots()).toEqual([evening, morning]);
      expect(media()).toEqual(streams);
      const revised = db.prepare(`SELECT r.Url, m.Title, i.SourceUrl, l.PublishedRevision
        FROM RemoteStream r JOIN RemoteStreamMetadata m ON m.RemoteStreamId=r.Id
        JOIN ChannelPackageSource s ON s.MediaItemId=r.Id
        JOIN AddonMediaList l ON l.Id=s.AddonMediaListId
        JOIN AddonMediaListItem i ON i.AddonMediaListId=l.Id AND i.ProviderId=s.ProviderId
        WHERE r.Id=?`);
      const updated = { Url: 'https://media.example.org/watch/revised', Title: 'Revised bulletin',
        SourceUrl: 'https://media.example.org/watch/revised', PublishedRevision: 2 };
      expect(revised.get(morning.MediaItemId)).toEqual(updated);
      await isolatedWebHost.restart();
      expect(revised.get(morning.MediaItemId)).toEqual(updated);

      await page.goto(manageUrl);
      const row = page.locator(`[data-testid="channel-package-managed"][data-channel-id="${id}"]`);
      await expect(row.getByTestId('channel-package-refresh')).toHaveCount(0);
      await row.getByTestId('channel-package-detach').click();
      await page.getByTestId('channel-package-detach-cancel').click();
      await expect(row).toBeVisible();
      await row.getByTestId('channel-package-detach').click();
      await page.getByTestId('channel-package-detach-confirm').click();
      await expect(page.getByTestId('channel-package-status')).toBeVisible();
      await page.goto(manageUrl);
      await expect(row).toHaveCount(0);
      expect(db.prepare('SELECT ChannelId FROM ChannelPackage WHERE ChannelId=?').get(id)).toBeUndefined();
      expect(identity()).toEqual(saved);
      expect(slots()).toEqual([evening, morning]);
      expect(media()).toEqual(streams);

      // Explicit deletion is a separate, hydrated channel action.
      const editor = await browser.newContext({ baseURL });
      try {
        const channels = await editor.newPage();
        await channels.goto('/channels');
        await waitForHydration(channels);
        await channels.getByRole('row').filter({ hasText: 'Local news' })
          .getByRole('button', { name: 'Delete channel · Local news', exact: true }).click();
        const dialog = channels.locator('#channel-delete-dialog');
        await expect(dialog).toContainText('Local news');
        expect(identity()).toEqual(saved);
        await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
        await expect.poll(() => db.prepare('SELECT Id FROM Channel WHERE Id=?').get(id)).toBeUndefined();
        expect(media()).toEqual(streams);
      } finally { await editor.close(); }
    } catch (error) {
      await test.info().attach('channel-package-progress', {
        body: JSON.stringify(progress(db)), contentType: 'application/json',
      });
      throw error;
    } finally {
      db.close();
      await context.close();
    }
  });

test('served channel package selects Dutch alternate audio and burns French subtitles',
  async ({ browser, isolatedWebHost }) => {
    test.skip(process.platform === 'win32', 'Fixture add-on uses a POSIX shell entry point');
    test.setTimeout(300_000);
    const { baseURL, databasePath } = isolatedWebHost;
    const context = await browser.newContext({ baseURL, javaScriptEnabled: false });
    const db = new DatabaseSync(databasePath);
    try {
      db.exec('PRAGMA busy_timeout=5000');
      installProvider(db, dirname(databasePath));
      await initialImport(await context.newPage());
      const { ChannelId } = publication(db);
      const channel = db.prepare(`UPDATE Channel SET PreferredAudioLanguageCode='nld',
        PreferredSubtitleLanguageCode='fra', SubtitleMode=3 WHERE Id=? RETURNING Number`).get(ChannelId)!;
      await settled(db, 'ready');
      const files = db.prepare(`SELECT f.Path FROM MediaFile f JOIN MediaVersion v ON v.Id=f.MediaVersionId
        WHERE v.RemoteStreamId IS NOT NULL`).all();
      expect(files).toHaveLength(2);
      // Operator sidecars belong beside the managed YAML, never in the ZIP.
      // The short English cue cannot pass the French line-width check.
      for (const { Path } of files) {
        const base = String(Path).replace(/\.ya?ml$/i, '');
        expect(base).not.toBe(Path);
        writeFileSync(base + '.en.srt', '1\n00:00:00,000 --> 00:00:30,000\nHI\n');
        writeFileSync(base + '.fr.srt', '1\n00:00:00,000 --> 00:00:30,000\nBONJOUR LE MONDE\n');
      }
      const editor = await browser.newContext({ baseURL });
      try {
        const page = await editor.newPage();
        await page.goto('/media/libraries');
        await waitForHydration(page);
        await page.getByRole('button', { name: 'Scan Library', exact: true }).click({ timeout: 30_000 });
        await expect.poll(() => db.prepare(`SELECT Language FROM Subtitle
          WHERE RemoteStreamMetadataId IS NOT NULL ORDER BY Language`).all().map(row => row.Language),
        // The scanner stores bibliographic fre. The channel requests terminology fra.
        { timeout: 60_000 }).toEqual(['eng', 'eng', 'fre', 'fre']);
      } finally { await editor.close(); }
      const audioFile = join(dirname(databasePath), 'output.pcm');
      const pixels = execFileSync(ffmpeg, ['-nostdin', '-v', 'error', '-i',
        `${baseURL}/iptv/channel/${channel.Number}.ts?mode=ts`,
        '-map', '0:v:0', '-vf', 'fps=2,scale=320:180', '-t', '4',
        '-pix_fmt', 'rgb24', '-f', 'rawvideo', 'pipe:1',
        '-map', '0:a:0', '-ac', '1', '-ar', '8000', '-t', '4', '-f', 's16le', audioFile],
      { timeout: 60_000, maxBuffer: 2 * 1024 * 1024 });
      const pcm = readFileSync(audioFile);
      // Count upward zero crossings in separate half-second windows so a
      // programme transition cannot distort the entire frequency estimate.
      const frequencies: number[] = [];
      for (let offset = 0; offset + 8000 <= pcm.length; offset += 8000) {
        let crossings = 0;
        for (let i = offset + 2; i < offset + 8000; i += 2) {
          if (pcm.readInt16LE(i - 2) <= 0 && pcm.readInt16LE(i) > 0) crossings++;
        }
        frequencies.push(crossings * 2);
      }
      const widths: number[] = [];
      const frame = 320 * 180 * 3;
      for (let offset = 0; offset + frame <= pixels.length; offset += frame) {
        let left = 320, right = 0;
        for (let i = offset + 320 * 120 * 3; i < offset + frame; i += 3) {
          if (pixels[i] > 170 && pixels[i + 1] > 170 && pixels[i + 2] > 170) {
            const x = ((i - offset) / 3) % 320;
            left = Math.min(left, x);
            right = Math.max(right, x);
          }
        }
        widths.push(Math.max(0, right - left));
      }
      const results = JSON.stringify({ frequencies, widths });
      await test.info().attach('decoded-track-selection', { body: results, contentType: 'application/json' });
      expect(frequencies.filter(hz => hz > 850 && hz < 910).length, results).toBeGreaterThanOrEqual(5);
      expect(widths.filter(width => width > 45).length, results).toBeGreaterThanOrEqual(4);
    } finally {
      db.close();
      await context.close();
    }
  });

for (const javaScriptEnabled of [false, true]) {
  test(`individual package recovery and availability (JavaScript ${javaScriptEnabled})`, async ({ browser, isolatedWebHost }) => {
    test.skip(process.platform === 'win32', 'Fixture add-on uses a POSIX shell entry point');
    test.setTimeout(360_000);
    const { baseURL, databasePath } = isolatedWebHost;
    const context = await browser.newContext({ baseURL, javaScriptEnabled });
    const db = new DatabaseSync(databasePath);
    try {
      db.exec('PRAGMA busy_timeout=5000');
      const page = await context.newPage();
      const dutch = !javaScriptEnabled;
      if (dutch) await page.request.post('/admin-api/settings/ui/save', {
        form: { language: 'nl', is_dark_mode: 'true' }, maxRedirects: 0,
      });
      await page.goto('/settings/addons?view=sources');
      await allowUnknownAddonSources(page);
      await review(page, packageRevision('repair'), javaScriptEnabled);
      await page.getByTestId('channel-package-confirm').click();
      await expect(page.getByTestId('channel-package-created')).toBeVisible();
      const failed = await settled(db, 'failed');
      const report = page.getByTestId('package-report');
      const row = (id: string) => report.getByTestId('package-programme').filter({ hasText: id });
      const health = async (status: string) => {
        expect((await page.request.post('/admin-api/system/health/refresh')).ok()).toBe(true);
        await page.goto('/system/health');
        await expect(page.locator('tr[data-status]').filter({
          hasText: dutch ? 'Kanaalprogrammering' : 'Channel programming',
        })).toHaveAttribute('data-status', status);
      };
      await page.getByTestId('channel-package-items').click();
      if (javaScriptEnabled) await waitForHydration(page);
      await expect(row('morning')).toContainText(dutch ? 'Geen aanbieder' : 'No provider');
      await expect(report.getByTestId('package-unknown')).toContainText(dutch ? 'Onbekend' : 'Unknown');
      await expect(report.getByTestId('package-retry')).toHaveCount(3);
      await expect(report).not.toContainText('media.example.org');
      await health('Warning');
      await page.locator('tr[data-status]').filter({
        hasText: dutch ? 'Kanaalprogrammering' : 'Channel programming',
      }).locator('a').click();
      await expect(report).toBeVisible();

      // The provider appears after confirmation. No operation here writes
      // a programme, package, playlist or media record for the host.
      installProvider(db, dirname(databasePath));
      await page.goto(manageUrl);
      await page.getByTestId('channel-package-items').click();
      const retry = async (id: string) => {
        const previous = publication(db);
        await row(id).getByTestId('package-retry').click();
        await expect(page.getByTestId('package-state')).toContainText(dutch ? 'Nieuwe poging' : 'Retry queued');
        const current = await settled(db, 'ready', Number(previous.Revision));
        expect(current.Sha256).toBe(failed.Sha256);
        await page.getByTestId('package-reload').click();
      };
      await retry('morning');
      await expect(row('morning').getByTestId('package-retry')).toHaveCount(0);
      await expect(row('evening')).toContainText(dutch ? 'Geen aanbieder' : 'No provider');
      // Reject a replay against a previously reviewed programme position.
      const stale = await page.request.post('/admin-api/channels/packages/manage', { form: {
        channel_id: String(failed.ChannelId), revision: String(failed.Revision), position: '2', action: 'retry',
      }, maxRedirects: 0 });
      expect(stale.headers().location).toContain('manage-error');
      await retry('blocked');
      await page.setViewportSize({ width: 320, height: 800 });
      expect(await report.evaluate(element => element.scrollWidth <= element.clientWidth + 1)).toBe(true);
      for (const [group, id] of [['unknown', 'evening'], ['unavailable', 'blocked'], ['available', 'morning']]) {
        const link = report.getByTestId(`package-${group}`);
        await expect(link.locator('strong')).toHaveText('1');
        await link.focus();
        await page.keyboard.press('Enter');
        await expect(link).toHaveAttribute('aria-current', 'page');
        await expect(report.getByTestId('package-programme')).toHaveCount(1);
        await expect(row(id)).toHaveAttribute('data-availability', group);
      }
      await report.getByTestId('package-all').click();

      // A discarded ZIP names the same programme at a different position
      // and URL. Only the original source may be retried after rejection.
      const current = publication(db);
      await review(page, packageRevision('unavailable'), javaScriptEnabled);
      await page.getByTestId('channel-package-confirm').click();
      await expect(page.getByTestId('channel-package-replaced')).toBeVisible();
      const rejected = await settled(db, 'failed', Number(current.Revision));
      expect(rejected.Sha256).toBe(current.Sha256);
      await page.goto(manageUrl);
      await page.getByTestId('channel-package-items').click();
      await expect(report.getByTestId('package-programme')).toHaveCount(1);
      await expect(report.getByTestId('package-retry')).toHaveCount(0);
      await expect(report).not.toContainText('private-path');
      const toggle = report.getByTestId('package-switch-report');
      await expect(toggle).toHaveText(dutch ? 'Huidige programmering' : 'Current programming');
      await toggle.click();
      await expect(report.getByTestId('package-programme')).toHaveCount(3);
      await expect(row('evening')).toHaveAttribute('value', '3');
      await report.getByTestId('package-unknown').click();
      await expect(report.getByTestId('package-programme')).toHaveCount(1);
      await retry('evening');
      await expect(toggle).toHaveCount(0);
      await expect(report.getByTestId('package-available').locator('strong')).toHaveText('2');
      await expect(report.getByTestId('package-retry')).toHaveCount(1);
      // A corrected archive removes the genuinely unavailable programme.
      const before = publication(db);
      await review(page, packageRevision('returned'), javaScriptEnabled);
      await page.getByTestId('channel-package-confirm').click();
      await expect(page.getByTestId('channel-package-replaced')).toBeVisible();
      await settled(db, 'ready', Number(before.Revision));
      await health('Pass');
      await page.goto(manageUrl);
      await page.getByTestId('channel-package-detach').click();
      await page.getByTestId('channel-package-detach-confirm').click();
      await expect(page.getByTestId('channel-package-status')).toBeVisible();
      await expect(page.getByTestId('channel-package-items')).toHaveCount(0);
      expect(db.prepare('SELECT IsEnabled FROM Channel WHERE Id=?').get(failed.ChannelId)).toEqual({ IsEnabled: 1 });
    } finally {
      db.close();
      await context.close();
    }
  });
}

for (const javaScriptEnabled of [false, true]) {
test(`management checks opt-in daily refresh, stale actions and manual admission (JavaScript ${javaScriptEnabled})`,
  async ({ browser, isolatedWebHost }) => {
    test.setTimeout(120_000);
    const { baseURL, databasePath } = isolatedWebHost;
    const context = await browser.newContext({ baseURL, javaScriptEnabled });
    const db = new DatabaseSync(databasePath);
    try {
      db.exec('PRAGMA busy_timeout=5000');
      const page = await context.newPage();
      if (javaScriptEnabled) await page.request.post('/admin-api/settings/ui/save', {
        form: { language: 'nl', is_dark_mode: 'false' }, maxRedirects: 0,
      });
      await initialImport(page);
      const initial = await settled(db, 'failed');
      expect(initial.RefreshAt).toBeNull();
      // This test covers only the controls and durable admission. Classify
      // the isolated profile's terminal import as remote, retaining bundled
      // bytes so no external DNS or HTTPS request can leave this fixture.
      db.prepare('UPDATE ChannelPackage SET IsRemote=1 WHERE ChannelId=?').run(initial.ChannelId);
      await page.goto('/settings/addons?view=sources');
      await page.locator('#install-from-file form[action$="/unknown-sources"] button').click();
      await expect(page.locator('#install-from-file input[type=file]')).toBeDisabled();

      const stale = await context.newPage();
      await stale.goto(manageUrl);
      await page.goto(manageUrl);
      if (javaScriptEnabled) await waitForHydration(page);
      const daily = page.getByTestId('channel-package-daily');
      const status = page.getByTestId('channel-package-status');
      const before = Math.floor(Date.now() / 1000);
      await daily.click();
      await expect(status).toBeVisible();
      const scheduled = publication(db);
      expect(Number(scheduled.RefreshAt)).toBeGreaterThanOrEqual(before + 86400);
      expect(Number(scheduled.RefreshAt)).toBeLessThanOrEqual(Math.floor(Date.now() / 1000) + 86400);
      await stale.getByTestId('channel-package-refresh').click();
      await expect(stale.getByTestId('channel-package-error')).toBeVisible();
      expect(publication(db)).toEqual(scheduled);

      await page.goto(manageUrl);
      await daily.click();
      await expect(status).toBeVisible();
      const manual = publication(db);
      expect(manual.RefreshAt).toBeNull();
      await page.goto(manageUrl);
      await page.getByTestId('channel-package-refresh').click();
      await expect(status).toBeVisible();
      const complete = await settled(db, 'failed', Number(manual.Revision));
      expect(complete.RefreshAt).toBeNull();
      expect(complete.Sha256).toBe(initial.Sha256);
    } finally {
      db.close();
      await context.close();
    }
  });
}
