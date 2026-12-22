import { expect } from '@playwright/test';
import { DatabaseSync } from 'node:sqlite';
import { waitForHydration } from './hydration';
import { test } from './isolated-web-host';

function seedLists(db: DatabaseSync) {
  // A disabled provider keeps the overview independent of remote discovery.
  const addonId = 'org.example.overview';
  const manifest = {
    manifest_version: 5, id: addonId, version: '1.0.0',
    name: { 'en-US': 'Synthetic overview provider' },
    summary: { 'en-US': 'Overview fixture' },
    license: 'MIT', source_url: 'https://example.invalid/overview', host_version: '*',
    capabilities: [{ id: 'addon.check.v1' }, { id: 'media-list.list.v6' }], dependencies: [],
    entrypoints: { any: { path: 'unused.sh', kind: 'posix_shell' } },
    permissions: { network_hosts: [], media_read: false, managed_ffmpeg: false, external_commands: [] },
    settings: [], panels: [],
  };
  db.exec('PRAGMA busy_timeout=10000; BEGIN IMMEDIATE;');
  db.prepare(`INSERT INTO "AddonInstallation" (
    "AddonId", "Version", "Enabled", "PackageSha256", "ContentSha256", "ManifestJson",
    "InstallPath", "InstalledAt", "UpdatedAt", "TrustTier"
  ) VALUES (?, '1.0.0', 0, 'synthetic-package', 'synthetic-content', ?,
    'unused', '2026-09-01T00:00:00Z', '2026-09-01T00:00:00Z', 'verified')`).run(addonId, JSON.stringify(manifest));
  const insert = db.prepare(`INSERT INTO "AddonMediaList" (
    "Id", "AddonId", "ProviderId", "SourceUrl", "Name", "ItemCount", "AutoRefresh",
    "RefreshCadence", "GeneratePlaylist", "ReviewState", "PresentationKind",
    "RequestedPresentationKind", "PublishedRevision", "DraftRevision", "LastError", "ReviewError"
  ) VALUES (?, ?, ?, ?, ?, 0, 0, 4, 0, 1, 0, 0, 0, 7, ?, ?)`);
  for (let n = 1; n <= 21; n++) {
    const number = String(n).padStart(2, '0');
    insert.run(710000 + n, addonId, 'source-' + number, 'https://example.invalid/' + number,
      'Overview ' + number, n > 10 && n < 21 ? 'Synthetic refresh failure' : null,
      n === 21 ? 'Synthetic review failure' : null);
  }
  db.exec('COMMIT;');
}

for (const state of ['no JS', 'pending WASM', 'hydrated'] as const) {
  test(`deleting an add-on list requires explicit confirmation (${state})`, async ({
    browser, isolatedWebHost: host,
  }) => {
    test.setTimeout(90_000);
    const db = new DatabaseSync(host.databasePath);
    const page = await browser.newPage({
      baseURL: host.baseURL, javaScriptEnabled: state !== 'no JS', viewport: { width: 320, height: 840 },
    });
    let resume!: () => void;
    const paused = new Promise<void>(resolve => { resume = resolve; });
    try {
      seedLists(db);
      await page.request.post('/admin-api/settings/ui/save', {
        form: { language: 'en-us', is_dark_mode: 'true' }, maxRedirects: 0,
      });
      if (state === 'pending WASM') {
        await page.route(/\.wasm(?:\?|$)/, async route => {
          await paused;
          await route.continue();
        });
      }
      const posts: string[] = [];
      page.on('request', request => {
        const path = new URL(request.url()).pathname;
        if (request.method() === 'POST' && /^\/admin-api\/(addon-lists\/delete|delete_addon_media_list)/.test(path)) {
          posts.push(path);
          resume(); // Allow the redirected overview to hydrate after native confirmation.
        }
      });
      await page.goto('/media/addon-lists?page_size=10', { waitUntil: 'domcontentloaded' });
      if (state === 'hydrated') await waitForHydration(page);
      const trigger = page.getByRole('group', { name: 'Overview 02', exact: true })
        .getByRole('button', { name: 'Delete add-on list' });
      const dialog = page.getByRole('dialog', { name: 'Confirm Delete' });
      const cancel = dialog.getByRole('button', { name: 'Cancel' });
      const list = db.prepare('SELECT Name FROM AddonMediaList WHERE Id = ?');
      await trigger.press('Enter');
      await expect(dialog).toContainText('Overview 02');
      await expect(dialog).toHaveAttribute('id', state === 'hydrated'
        ? 'addon-media-list-delete-dialog' : 'addon-list-delete-710002');
      await expect(cancel).toBeFocused();
      await cancel.click();
      await expect(dialog).toBeHidden();
      expect(posts).toEqual([]);
      expect(list.get(710002)?.Name).toBe('Overview 02');
      await trigger.click();
      await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
      await expect(trigger).toHaveCount(0);
      expect(posts).toHaveLength(1);
      expect(posts[0]).toMatch(state === 'hydrated' ? /\/delete_addon_media_list/ : /\/addon-lists\/delete$/);
      expect(list.get(710002)).toBeUndefined();
      expect(list.get(710001)?.Name).toBe('Overview 01');
    } finally {
      resume();
      db.close();
      await page.close();
    }
  });
}

for (const javaScriptEnabled of [true, false]) {
  test(`warning filter spans all lists and preserves paging and navigation (JS=${javaScriptEnabled})`, async ({
    browser, isolatedWebHost: host,
  }) => {
    test.setTimeout(90_000);
    const db = new DatabaseSync(host.databasePath);
    const page = await browser.newPage({ baseURL: host.baseURL, javaScriptEnabled, viewport: { width: 320, height: 840 } });
    try {
      seedLists(db);
      await page.request.post('/admin-api/settings/ui/save', {
        form: { language: 'en-us', is_dark_mode: 'true' }, maxRedirects: 0,
      });
      const overview = page.locator('[data-addon-lists]');
      const rows = overview.locator('tbody tr');
      const filter = overview.getByRole('switch', { name: 'Show only lists with warnings' });
      await page.goto('/media/addon-lists?page_size=10');
      if (javaScriptEnabled) await waitForHydration(page);
      await expect(rows).toHaveCount(10);
      await expect(rows.first()).toContainText('Overview 01');
      await filter.press('Space');
      await expect(filter).toHaveAttribute('aria-checked', 'true');
      if (javaScriptEnabled) await waitForHydration(page);
      await expect(rows).toHaveCount(10);
      await expect(rows.first()).toContainText('Overview 11');
      await expect(rows.first()).toContainText('Warning');
      expect(await overview.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
      let refreshes = 0;
      if (javaScriptEnabled) {
        await page.route('**/admin-api/list_addon_media_lists*', async route => {
          if (++refreshes === 1) {
            await route.fulfill({ status: 503, contentType: 'text/plain', body: 'Synthetic list outage' });
          } else {
            await route.continue();
          }
        });
      }
      await page.reload();
      if (javaScriptEnabled) {
        await waitForHydration(page);
        const retry = overview.getByRole('alert').getByRole('button', { name: 'Retry' });
        await expect(retry).toBeVisible();
        await expect(overview.getByText('No lists have warnings.')).toBeHidden();
        await expect(rows).toHaveCount(10);
        await expect(rows.first()).toContainText('Overview 11');
        await retry.click();
        await expect(retry).toBeHidden();
        expect(refreshes).toBe(2);
      }
      await expect(filter).toHaveAttribute('aria-checked', 'true');
      await overview.getByRole(javaScriptEnabled ? 'button' : 'link', { name: 'Next page', exact: true }).click();
      await expect(rows).toHaveCount(1);
      await expect(rows.first()).toContainText('Overview 21');
      const title = rows.getByRole('link', { name: 'Overview 21', exact: true });
      await expect(title).toHaveAttribute('href', '/media/addon-lists/710021');
      expect(db.prepare("SELECT Value FROM ConfigElement WHERE Key = 'pages.addon_media_lists.page_size'").get()?.Value).toBe('10');
      await filter.click();
      await expect(filter).toHaveAttribute('aria-checked', 'false');
      await expect(rows.first()).toContainText('Overview 01');
      await page.goBack();
      await expect(filter).toHaveAttribute('aria-checked', 'true');
      await expect(rows.first()).toContainText('Warning');
    } finally {
      db.close();
      await page.close();
    }
  });
}
