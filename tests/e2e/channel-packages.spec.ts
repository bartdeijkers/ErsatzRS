import { expect, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, renameSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { allowUnknownAddonSources } from './helpers/addon-sources';
import { waitForHydration } from './hydration';
import { test } from './isolated-web-host';

const fixture = join(process.cwd(), 'tests', 'fixtures', 'channel-package');
const uploadUrl = '/channels?package=upload#channel-package';
const sourcesUrl = '/settings/addons?view=sources';

function packageZip(remote = false) {
  return execFileSync(process.platform === 'win32' ? 'python' : 'python3', ['-c', `
import io, json, pathlib, sys, zipfile
out = io.BytesIO()
root = pathlib.Path(sys.argv[1])
with zipfile.ZipFile(out, 'w') as archive:
    if sys.argv[2] == 'remote':
        manifest = json.loads((root / 'channel.json').read_text(encoding='utf-8'))
        manifest['feed'] = {'url':'https://schedules.example.org/private-path?example=hidden'}
        archive.writestr('channel.json', json.dumps(manifest))
    else:
        archive.write(root / 'channel.json', 'channel.json')
        archive.write(root / 'feed.ndjson', 'feed.ndjson')
    archive.write(root / 'logo.png', 'logo.png')
sys.stdout.buffer.write(out.getvalue())
`, fixture, remote ? 'remote' : 'bundled']);
}

function snapshot(databasePath: string) {
  const db = new DatabaseSync(databasePath, { readOnly: true });
  try {
    db.exec('PRAGMA busy_timeout=5000');
    const counts = db.prepare(`SELECT
      (SELECT COUNT(*) FROM Channel) AS channels,
      (SELECT COUNT(*) FROM GraphicsElement) AS graphics,
      (SELECT COUNT(*) FROM ChannelPackage) AS packages,
      (SELECT COUNT(*) FROM ChannelPackageGraphic) AS images`).get()!;
    const rows = db.prepare(`SELECT p.ChannelId, p.Sha256, p.LogoFile, c.Name, c.Number,
      c.IsEnabled, c.ShowInEpg, a.Path, g.GraphicId, g.ImageFile, g.GraphicsElementId,
      e.Location, e.ScaleWidthPercent, e.OpacityPercent, json_extract(e.Config, '$.image') AS image,
      (SELECT COUNT(*) FROM Playout WHERE ChannelId = c.Id) AS playouts
      FROM ChannelPackage p
      JOIN Channel c ON c.Id = p.ChannelId
      JOIN Artwork a ON a.ChannelId = p.ChannelId AND a.ArtworkKind = 2
      JOIN ChannelPackageGraphic g ON g.PackageId = p.PackageId
      JOIN GraphicsElement e ON e.Id = g.GraphicsElementId
      WHERE p.PackageId = 'demo.news'`).all();
    return { counts, rows };
  } finally { db.close(); }
}

async function upload(page: Page, buffer: Buffer) {
  const form = page.getByTestId('channel-package-upload');
  await form.locator('input[name="package"]').setInputFiles({
    name: 'news.zip', mimeType: 'application/zip', buffer,
  });
  await form.locator('button[type="submit"]').click();
}

async function expectStale(page: Page, token: string, sha256: string) {
  const response = await page.request.post('/admin-api/channels/packages/confirm', {
    headers: { Origin: new URL(page.url()).origin }, form: { token, sha256 }, maxRedirects: 0,
  });
  expect(response.status()).toBe(303);
  expect(response.headers().location).toBe('/channels?package=stale#channel-package');
}

async function expectDisabledEditor(page: Page, number: string) {
  const name = page.locator('input[name="name"]');
  await expect(name).toHaveValue('News');
  await expect(name).toBeEditable();
  await expect(page.locator('input[name="number"]')).toHaveValue(number);
  const enabled = page.locator('input[name="is_enabled"]');
  await expect(enabled).toHaveCount(1);
  await expect(enabled).not.toBeChecked();
}

test.use({ offlineHostHttps: true });

for (const javaScriptEnabled of [true, false]) {
  test(`reviews and imports one disabled channel package with JavaScript=${javaScriptEnabled}`, async ({ browser, isolatedWebHost }) => {
    test.setTimeout(120_000);
    const { baseURL, databasePath } = isolatedWebHost;
    const context = await browser.newContext({ baseURL, javaScriptEnabled });
    try {
      const page = await context.newPage();
      const initial = snapshot(databasePath);
      const zip = packageZip();
      const digest = createHash('sha256').update(zip).digest('hex');
      const png = readFileSync(join(fixture, 'logo.png'));
      const preview = page.getByTestId('channel-package-preview');
      const confirm = page.getByTestId('channel-package-confirm');
      const review = async () => {
        await page.goto(uploadUrl);
        if (javaScriptEnabled) await waitForHydration(page);
        await upload(page, zip);
        await expect(preview).toContainText('demo.news');
        await expect(preview).toContainText('News');
        await expect(preview).not.toContainText('media.example.org');
        await expect(preview.locator('img')).toHaveAttribute('src', 'data:image/png;base64,' + png.toString('base64'));
        await expect(preview.locator('dd')).toHaveText(['2', '1', digest]);
        await expect(preview.locator('input[name="sha256"]')).toHaveValue(digest);
        return preview.locator('form[action$="/confirm"] input[name="token"]').inputValue();
      };

      await page.goto('/channels');
      if (javaScriptEnabled) await waitForHydration(page);
      await page.locator('a[href*="package=upload"]').click();
      await expect(page.getByTestId('channel-package-gate')).toBeVisible();
      await expect(page.locator('#channel-package input[type="file"]')).toHaveCount(0);
      const denied = await page.request.post('/admin-api/channels/packages/preview', {
        headers: { Origin: baseURL }, maxRedirects: 0,
        multipart: { package: { name: 'news.zip', mimeType: 'application/zip', buffer: zip } },
      });
      expect(denied.status()).toBe(303);
      expect(denied.headers().location).toBe('/channels?package=disabled#channel-package');
      expect(snapshot(databasePath)).toEqual(initial);

      const policy = await context.newPage();
      await policy.goto(sourcesUrl);
      await allowUnknownAddonSources(policy);
      // The upload URL is already open with a fragment. A fragment-only
      // navigation would keep the old server-rendered permission state.
      await page.reload();
      await expect(page.getByTestId('channel-package-upload')).toBeVisible();
      await upload(page, Buffer.from('not a ZIP'));
      await expect(page.getByTestId('channel-package-error')).toBeVisible();
      expect(snapshot(databasePath)).toEqual(initial);

      await upload(page, packageZip(true));
      await expect(preview).toContainText('schedules.example.org');
      await expect(preview).not.toContainText('private-path');
      await expect(preview).not.toContainText('example=hidden');
      await page.setViewportSize({ width: 320, height: 720 });
      await expect(confirm).toBeVisible();
      const panel = page.locator('#channel-package');
      await expect.poll(() => panel.evaluate(node =>
        node.scrollWidth <= node.clientWidth + 1 && node.getBoundingClientRect().right <= innerWidth + 1,
      )).toBe(true);
      await page.getByTestId('channel-package-cancel').click();
      await expect(preview).toHaveCount(0);
      await page.setViewportSize({ width: 1280, height: 800 });

      const cancelled = await review();
      expect(snapshot(databasePath)).toEqual(initial);
      await page.getByTestId('channel-package-cancel').click();
      await expect(page.locator('#channel-package [role="status"]')).toBeVisible();
      await expect(preview).toHaveCount(0);
      await expectStale(page, cancelled, digest);
      expect(snapshot(databasePath)).toEqual(initial);

      const changed = await review();
      const foreign = await page.request.post('/admin-api/channels/packages/confirm', {
        headers: { Origin: 'https://other.example.org' },
        form: { token: changed, sha256: digest }, maxRedirects: 0,
      });
      expect(foreign.status()).toBe(403);
      await expectStale(page, changed, '0'.repeat(64));
      expect(snapshot(databasePath)).toEqual(initial);

      await review();
      await policy.locator('#install-from-file form[action$="/unknown-sources"] button').click();
      await expect(policy.locator('#install-from-file input[type=file]')).toBeDisabled();
      await confirm.click();
      await expect(page).toHaveURL(/package=(disabled|stale)\b/);
      await expect(page.getByTestId('channel-package-gate')).toBeVisible();
      expect(snapshot(databasePath)).toEqual(initial);
      await allowUnknownAddonSources(policy);
      await policy.close();

      const accepted = await review();
      await confirm.click();
      const created = page.getByTestId('channel-package-created');
      await expect(created).toBeVisible();
      const imported = snapshot(databasePath);
      expect(imported.counts).toEqual({
        channels: Number(initial.counts.channels) + 1,
        graphics: Number(initial.counts.graphics) + 1,
        packages: 1, images: 1,
      });
      expect(imported.rows).toHaveLength(1);
      const [row] = imported.rows;
      expect(row).toMatchObject({
        Name: 'News', IsEnabled: 0, ShowInEpg: 0, playouts: 0,
        Sha256: digest, Path: row.LogoFile, GraphicId: 'station',
        Location: 2, ScaleWidthPercent: 12, OpacityPercent: 80,
      });
      expect(row.LogoFile).toMatch(/^[a-f0-9-]+\.png$/);
      expect(row.ImageFile).toMatch(/^[a-f0-9-]+\.png$/);
      const image = join(dirname(databasePath), 'state', 'data', 'channel-packages', String(row.ImageFile));
      expect(row.image).toBe(image);
      const editorUrl = '/channels/' + row.ChannelId;
      await expect(created).toHaveAttribute('href', editorUrl);
      await created.click();
      await expectDisabledEditor(page, String(row.Number));
      await expectStale(page, accepted, digest);

      await review();
      await confirm.click();
      await expect(page).toHaveURL(/package=conflict\b/);
      await expect(page.getByTestId('channel-package-error')).toBeVisible();
      expect(snapshot(databasePath)).toEqual(imported);

      const pending = await review();
      await isolatedWebHost.restart();
      await expectStale(page, pending, digest);
      await page.goto(editorUrl);
      await expectDisabledEditor(page, String(row.Number));
      expect(snapshot(databasePath)).toEqual(imported);
      const logo = await page.request.get('/iptv/logos/' + row.LogoFile);
      expect(logo.ok()).toBe(true);
      expect(await logo.body()).toEqual(png);
      expect(readFileSync(image)).toEqual(png);

      // Exercise the real check against an imported image in this disposable profile.
      const health = page.locator('tr[data-status]').filter({ hasText: 'Channel packages' });
      const refresh = async () => {
        const result = await page.request.post('/admin-api/system/health/refresh');
        expect(result.ok()).toBe(true);
        await page.goto('/system/health');
      };
      // An explicit refresh joins a run already in flight at startup.
      // Establish the healthy baseline before removing the image so that
      // the next check cannot join a pre-removal scan.
      await refresh();
      await expect(health).toHaveAttribute('data-status', 'Pass');
      renameSync(image, image + '.held');
      try {
        await refresh();
        await expect(health).toHaveAttribute('data-status', 'Warning');
        await expect(health.locator('a')).toHaveAttribute('href', editorUrl);
        await expect(health).not.toContainText(String(row.ImageFile));
      } finally {
        renameSync(image + '.held', image);
      }
      await refresh();
      await expect(health).toHaveAttribute('data-status', 'Pass');
    } finally { await context.close(); }
  });
}
