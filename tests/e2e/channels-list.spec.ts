import { expect, test } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';
import { waitForHydration } from './hydration';
import { test as isolatedTest } from './isolated-web-host';

const dbPath = process.env.E2E_DB_PATH;

function channelInsert(db: DatabaseSync) {
  return db.prepare(`
    INSERT INTO "Channel" (
      "UniqueId", "Number", "SortNumber", "Name", "FFmpegProfileId",
      "StreamingMode", "StreamSelectorMode", "SubtitleMode", "MusicVideoCreditsMode",
      "SongVideoMode", "PlayoutSource", "PlayoutMode", "TranscodeMode", "IdleBehavior",
      "IsEnabled", "ShowInEpg", "TeletextEnabled"
    ) VALUES (?, ?, CAST(? AS REAL), ?, (SELECT "Id" FROM "FFmpegProfile" ORDER BY "Id" LIMIT 1),
              5, 0, 0, 0, 0, 0, 0, 0, 0, ?, 0, ?)
  `);
}

isolatedTest('filtering and deleting the only channel on the last page return to valid rows', async ({
  browser, isolatedWebHost: host,
}) => {
  isolatedTest.setTimeout(60_000);
  const page = await browser.newPage({ baseURL: host.baseURL });
  const db = new DatabaseSync(host.databasePath);
  try {
    db.exec('PRAGMA busy_timeout = 10000');
    const insert = channelInsert(db);
    for (let n = 1; n <= 11; n++) {
      insert.run(randomUUID(), String(n), String(n), `Station ${n}`, n === 11 ? 0 : 1, 0);
    }
    await page.request.post('/admin-api/settings/ui/save', {
      form: { language: 'en-us', is_dark_mode: 'true' }, maxRedirects: 0,
    });
    await page.goto('/channels');
    await waitForHydration(page);
    const filter = page.getByRole('checkbox', { name: 'Show Disabled' });
    const rows = page.locator('main tbody tr');
    const pager = page.locator('main [data-pagination]');
    const range = pager.getByRole('status');
    const next = pager.getByRole('button', { name: 'Next page' });
    const expectFirstPage = async () => {
      await expect(range).toHaveText('1-10 of 10');
      await expect(rows).toHaveCount(10);
      await expect(rows.first()).toContainText('Station 1');
      await expect(rows.last()).toContainText('Station 10');
      await expect(next).toBeDisabled();
    };
    const showLastChannel = async () => {
      await filter.check();
      await expect(range).toHaveText('1-10 of 11');
      await next.click();
      await expect(range).toHaveText('11-11 of 11');
      await expect(rows).toHaveCount(1);
      await expect(rows).toContainText('Station 11');
    };
    await expectFirstPage();
    await showLastChannel();
    // Let the filtered rows arrive first. The old total must not allow a
    // second navigation to a page that no longer exists.
    let resume!: () => void;
    const paused = new Promise<void>(resolve => { resume = resolve; });
    await page.route('**/admin-api/count_channels*', async route => {
      await paused;
      await route.continue();
    }, { times: 1 });
    try {
      await filter.uncheck();
      await expect(rows).toHaveCount(10);
      await expect(next).toBeDisabled();
    } finally {
      resume();
    }
    await expectFirstPage();
    await showLastChannel();
    await rows.getByRole('button', { name: /^Delete channel.+Station 11$/ }).click();
    await page.locator('#channel-delete-dialog').getByRole('button', { name: 'Delete', exact: true }).click();
    await expectFirstPage();
    await expect(filter).toBeChecked();
    expect(db.prepare('SELECT 1 FROM "Channel" WHERE "Number" = ?').get('11')).toBeUndefined();
  } finally {
    db.close();
    await page.close();
  }
});

test('channel actions keep their target across filtering, resizing and delete confirmation', async ({
  page, browserName,
}) => {
  test.skip(!dbPath, 'Requires the disposable Playwright database');
  test.setTimeout(60_000); // Includes two live-session polling intervals.
  const db = new DatabaseSync(dbPath!);
  db.exec('PRAGMA busy_timeout = 10000');
  const visibleId = randomUUID();
  const disabledId = randomUUID();
  const name = `E2E ${'HiddenFromGuideWithLongUnbrokenName'.repeat(3)} ${browserName}`;
  const disabled = `E2E Disabled ${browserName}`;
  // Sort before the wrapper's channel 1, independent of other seeded pages.
  const prefix = browserName === 'chromium' ? '0.41' : '0.42';
  try {
    const insert = channelInsert(db);
    const { lastInsertRowid: id } = insert.run(visibleId, prefix + '1', prefix + '1', name, 1, 1);
    insert.run(disabledId, prefix + '2', prefix + '2', disabled, 0, 0);

    await page.request.post('/admin-api/settings/ui/save', {
      form: { language: 'en-us', is_dark_mode: 'true' }, maxRedirects: 0,
    });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.setViewportSize({ width: 1280, height: 900 });
    let active = false;
    await page.route('**/admin-api/list_active_channel_numbers*', route =>
      route.fulfill({ json: active ? [prefix + '1'] : [] }));
    let resume!: () => void;
    const paused = new Promise<void>(resolve => { resume = resolve; });
    await page.route(/\.wasm(?:\?|$)/, async route => {
      await paused;
      await route.continue();
    });
    const row = page.locator('tbody tr').filter({ hasText: name });
    const other = page.locator('tbody tr').filter({ hasText: disabled });
    try {
      await page.goto('/channels', { waitUntil: 'commit' });
      await expect(row.getByRole('link', { name: /Edit Channel/ })).toHaveAttribute('href', `/channels/${id}`);
      await expect(page.locator('[data-page-action="add-channel"]')).toHaveAttribute('href', '/channels/add');
    } finally {
      resume();
    }
    await waitForHydration(page);
    await expect(row.getByTitle('Channel hidden from EPG')).toBeVisible();
    await expect(other).toHaveCount(0);
    await page.getByRole('checkbox', { name: 'Show Disabled' }).press('Space');
    await expect(other.getByTitle('Channel disabled')).toBeVisible();
    await expect(other.getByRole('link', { name: /Channel teletext/ })).toHaveCount(0);
    await expect(row.getByRole('link', { name: /Channel teletext/ })).toHaveAttribute('href', `/channels/${id}/teletext`);
    await expect(row.getByRole('link', { name: /Channel jukebox|Troubleshoot channel/ })).toHaveCount(0);
    const stop = row.getByRole('button', { name: /Stop Transcode Session/ });
    await expect(stop).toHaveCount(0);
    active = true;
    await expect(stop).toBeVisible({ timeout: 15_000 });
    await expect(other.getByRole('button', { name: /Stop Transcode Session/ })).toHaveCount(0);
    const stopped = page.waitForRequest('**/admin-api/stop_channel_session*');
    await stop.click();
    expect(new URLSearchParams((await stopped).postData()!).get('number')).toBe(prefix + '1');
    active = false;
    await expect(stop).toHaveCount(0, { timeout: 15_000 });
    const edit = row.getByRole('link', { name: /Edit Channel/ });
    await expect(edit).toHaveAccessibleName(new RegExp(`^Edit Channel.+${name}$`));
    await expect(edit).toHaveAttribute('href', `/channels/${id}`);
    const table = page.locator('table').filter({ hasText: name });
    expect(await table.evaluate(el => el.parentElement!.scrollWidth <= el.parentElement!.clientWidth)).toBe(true);

    await page.setViewportSize({ width: 320, height: 800 });
    await expect(row.getByText(name, { exact: true })).toBeVisible();
    await expect(other).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
    const remove = row.getByRole('button', { name: new RegExp(`^Delete channel.+${name}$`) });
    const dialog = page.locator('#channel-delete-dialog');
    let deletes = 0;
    page.on('request', request => {
      if (new URL(request.url()).pathname.startsWith('/admin-api/delete_channel')) deletes++;
    });
    await remove.press('Enter');
    await expect(dialog).toContainText(`Are you sure you want to delete ${name}?`);
    const cancel = dialog.getByRole('button', { name: 'Cancel' });
    await expect(cancel).toBeFocused();
    await cancel.press('Enter');
    await expect(remove).toBeFocused();
    expect(deletes).toBe(0);

    await remove.press('Enter');
    await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
    await expect(row).toHaveCount(0);
    await expect(other).toBeVisible();
    await page.reload();
    await waitForHydration(page);
    await expect(row).toHaveCount(0);
    expect(deletes).toBe(1);
    const exists = db.prepare('SELECT 1 FROM "Channel" WHERE "UniqueId" = ?');
    expect(exists.get(visibleId)).toBeUndefined();
    expect(exists.get(disabledId)).toBeDefined();
  } finally {
    db.prepare('DELETE FROM "Channel" WHERE "UniqueId" IN (?, ?)').run(visibleId, disabledId);
    db.close();
  }
});
