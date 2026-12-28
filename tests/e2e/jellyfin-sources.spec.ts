import { expect } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { createServer } from 'node:http';
import { DatabaseSync } from 'node:sqlite';
import { waitForHydration } from './hydration';
import { test } from './isolated-web-host';

const sources = '/media/sources/jellyfin';

test('Jellyfin connects, survives an outage and retries a failed list refresh without losing its settings', async ({
  browser, isolatedWebHost: host,
}) => {
  test.setTimeout(90_000);
  const page = await browser.newPage({ baseURL: host.baseURL, viewport: { width: 320, height: 760 } });
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.name));
  const db = new DatabaseSync(host.databasePath);
  // Only serve the two discovery requests. Never record request headers or bodies.
  let discoveryUnavailable = false;
  const provider = createServer((request, response) => {
    response.setHeader('Content-Type', 'application/json');
    switch (request.url) {
      case '/System/Info':
        return response.end(JSON.stringify({ ServerName: 'Test Jellyfin', OperatingSystem: 'Synthetic' }));
      case '/Library/VirtualFolders':
        return response.end(JSON.stringify([
          { Name: 'Studio movies', CollectionType: 'movies', ItemId: 'movies' },
          { Name: 'Studio series', CollectionType: 'tvshows', ItemId: 'series' },
        ]));
      case '/offline/System/Info':
        discoveryUnavailable = true;
        response.statusCode = 503;
        return response.end('{}');
      default:
        response.statusCode = 503;
        response.end('{}');
    }
  });
  try {
    await new Promise<void>((resolve, reject) => {
      provider.once('error', reject);
      provider.listen(0, '127.0.0.1', resolve);
    });
    const listener = provider.address();
    if (!listener || typeof listener === 'string') throw new Error('Missing local Jellyfin fixture');
    const address = `http://127.0.0.1:${listener.port}`;
    const syntheticValue = randomUUID();
    db.exec('PRAGMA busy_timeout = 10000');
    await page.request.post('/admin-api/settings/ui/save', {
      form: { language: 'en-us', is_dark_mode: 'true' }, maxRedirects: 0,
    });
    await page.goto(sources);
    await waitForHydration(page);
    const main = page.locator('main');
    const configure = main.locator(`a[href="${sources}/edit"]`).filter({ visible: true });
    await expect(configure).toHaveCount(1);
    await configure.click();
    await expect(page).toHaveURL(sources + '/edit');
    await waitForHydration(page);
    const url = main.locator('input[type="url"]');
    const key = main.locator('input[type="password"]');
    const save = main.getByRole('button', { name: 'Save', exact: true });
    const saveConnection = async () => {
      // Wait for discovery and persistence before checking the resulting navigation or error.
      const saved = page.waitForResponse('**/admin-api/save_jellyfin_connection*');
      await save.click();
      await saved;
    };
    await url.fill(address);
    await save.click();
    await expect(main.getByText('API key is required.')).toBeVisible();
    await key.fill(syntheticValue);
    await saveConnection();
    await expect(page).toHaveURL(sources);
    await waitForHydration(page);
    const row = main.locator('tr').filter({ hasText: 'Test Jellyfin' });
    await expect(row).toContainText(address);
    const id = db.prepare('SELECT Id FROM JellyfinMediaSource').get()!.Id;
    const detail = `${sources}/${id}`;
    // The provider-detail suite exercises edits. Seed distinct choices here
    // to prove a failed connection change preserves both and the mapping.
    db.prepare("UPDATE JellyfinLibrary SET ShouldSyncItems = 1 WHERE ItemId = 'series'").run();
    db.prepare(`INSERT INTO JellyfinPathReplacement (JellyfinMediaSourceId, JellyfinPath, LocalPath)
      VALUES (?, '/fixture/remote', '/fixture/local')`).run(id);
    await row.locator(`a[href="${sources}/edit"]`).click();
    await expect(page).toHaveURL(sources + '/edit');
    await waitForHydration(page);
    await expect(url).toHaveValue(address);
    await url.fill(address + '/offline');
    await key.fill(randomUUID());
    await saveConnection();
    expect(discoveryUnavailable).toBe(true);
    await expect(main.getByText('Save failed: Check the server address, API key and library access.', {
      exact: true,
    })).toBeVisible();
    await expect(url).toHaveValue(address + '/offline');
    expect(db.prepare('SELECT Address FROM JellyfinConnection').all()).toEqual([{ Address: address }]);
    expect(db.prepare(`SELECT 1 FROM ConfigElement WHERE Key = 'jellyfin.current_server_api_key'
      AND Value = ?`).get(syntheticValue)).toBeDefined();

    // A failed hydration-time fetch must leave the server-rendered row
    // actionable. Retry should fetch once and clear the warning.
    let refreshes = 0;
    await page.route('**/admin-api/list_jellyfin_sources*', async route => {
      if (++refreshes === 1) {
        await route.fulfill({ status: 503, contentType: 'text/plain', body: 'Synthetic outage' });
      } else {
        await route.continue();
      }
    });
    const response = await page.goto(sources);
    expect((await response!.text()).includes(syntheticValue)).toBe(false);
    await waitForHydration(page);
    const retry = main.getByRole('alert').getByRole('button', { name: 'Retry' });
    await expect(retry).toBeVisible();
    await expect(row).toContainText(address);
    await retry.click();
    await expect(retry).toBeHidden();
    await expect.poll(() => refreshes).toBe(2);
    await expect(row).toContainText(address);
    expect(await main.evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
    await row.locator(`a[href="${detail}/libraries"]`).click();
    await expect(page).toHaveURL(detail + '/libraries');
    await waitForHydration(page);
    await expect(main.locator('tr').filter({ hasText: 'Studio series' }).getByRole('checkbox')).toBeChecked();
    await expect(main.locator('tr').filter({ hasText: 'Studio movies' }).getByRole('checkbox')).not.toBeChecked();
    await page.goto(sources);
    await waitForHydration(page);
    await row.locator(`a[href="${detail}/paths"]`).click();
    await expect(page).toHaveURL(detail + '/paths');
    await waitForHydration(page);
    await expect(main.locator('tr').filter({ hasText: '/fixture/remote' })).toContainText('/fixture/local');

    await page.goto(sources);
    await waitForHydration(page);
    const remove = row.getByRole('button', { name: /delete/i });
    const dialog = page.locator('#jellyfin-source-delete-dialog');
    await remove.press('Enter');
    await expect(dialog).toContainText('Test Jellyfin');
    await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(remove).toBeFocused();
    await remove.click();
    await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
    await expect(row).toHaveCount(0);
    await expect(configure).toHaveCount(1);
    expect(db.prepare('SELECT 1 FROM JellyfinMediaSource').get()).toBeUndefined();
    expect(errors).toEqual([]);
  } finally {
    provider.close();
    db.close();
    await page.close();
  }
});
