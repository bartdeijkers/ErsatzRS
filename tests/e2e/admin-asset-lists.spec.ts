import { expect } from '@playwright/test';
import { DatabaseSync } from 'node:sqlite';
import { waitForHydration } from './hydration';
import { test } from './isolated-web-host';

function prepareProfiles(db: DatabaseSync) {
  // Keep the configured default, which need not be the first seeded profile.
  const profile = db.prepare(`SELECT "Id", "Name" FROM "FFmpegProfile" WHERE "Id" = (
    SELECT "Value" FROM "ConfigElement" WHERE "Key" = 'ffmpeg.default_profile_id'
  )`).get() as { Id: number; Name: string };
  db.prepare('DELETE FROM "FFmpegProfile" WHERE "Id" <> ?').run(profile.Id);
  const columns = db.prepare('PRAGMA table_info("FFmpegProfile")').all() as { name: string }[];
  const settings = columns.filter(({ name }) => name !== 'Id' && name !== 'Name')
    .map(({ name }) => `"${name.replaceAll('"', '""')}"`).join(', ');
  const clone = db.prepare(`INSERT INTO "FFmpegProfile" ("Name", ${settings})
    SELECT ?, ${settings} FROM "FFmpegProfile" WHERE "Id" = ?`);
  return { first: profile.Name, insert: (name: string) => clone.run(name, profile.Id) };
}

function prepareWatermarks(db: DatabaseSync) {
  const logo = db.prepare(`INSERT INTO "ChannelWatermark" (
    "Name", "ImageSource", "Mode", "Location", "Size", "WidthPercent", "HorizontalMarginPercent",
    "VerticalMarginPercent", "FrequencyMinutes", "DurationSeconds", "Opacity", "PlaceWithinSourceContent",
    "ZIndex") VALUES (?, 1, 1, 0, 1, 15, 5, 5, 15, 15, 100, 0, 0)`);
  return { first: 'Asset 01', insert: (name: string) => logo.run(name) };
}

for (const route of ['/ffmpeg', '/watermarks']) {
  test(`${route} retains page size and returns to the previous page after deleting its last result`, async ({
    browser, isolatedWebHost: host,
  }) => {
    test.setTimeout(90_000);
    const page = await browser.newPage({ baseURL: host.baseURL });
    const db = new DatabaseSync(host.databasePath);
    const errors: string[] = [];
    page.on('pageerror', error => errors.push(error.message));
    const profiles = route === '/ffmpeg';
    const actions = page.locator('main [data-row-actions]');
    const pager = page.locator('main [data-pagination]');
    const size = pager.locator('[data-pagination-page-size]');
    const next = pager.getByRole('button', { name: 'Next page' });
    const previous = pager.getByRole('button', { name: 'Previous page' });
    const dialog = page.locator(profiles ? '#ffmpeg-profile-delete-dialog' : '#watermark-delete-dialog');
    const confirm = dialog.getByRole('button', { name: 'Delete', exact: true });
    const range = pager.getByRole('status');
    const open = async (path = route) => {
      await page.goto(path);
      await waitForHydration(page);
    };
    try {
      db.exec('PRAGMA busy_timeout = 10000; PRAGMA foreign_keys = ON;');
      await page.request.post('/admin-api/settings/ui/save', {
        form: { language: 'en-us', is_dark_mode: 'true' }, maxRedirects: 0,
      });
      const { first, insert } = profiles ? prepareProfiles(db) : prepareWatermarks(db);
      if (!profiles) {
        await open();
        await expect(page.locator('main tbody')).toContainText('No items to show yet.');
        await expect(pager).toBeHidden();
        await expect(actions).toHaveCount(0);
        insert(first);
      }

      await open();
      await expect(actions).toHaveCount(1);
      await expect(range).toHaveText('1-1 of 1');
      await expect(next).toBeDisabled();
      if (profiles) {
        await actions.getByRole('button', { name: /Delete/ }).click();
        await expect(dialog).toContainText(first);
        await confirm.click();
        await expect(page.getByText('The default FFmpeg profile cannot be deleted.')).toBeVisible();
        await expect(actions).toHaveCount(1);
      }
      await size.selectOption('10');
      for (let i = 2; i <= 14; i++) insert(`Asset ${String(i).padStart(2, '0')}`);
      await open(profiles ? '/ffmpeg/profiles' : route);
      await expect(size).toHaveValue('10');
      await expect(actions).toHaveCount(10);
      await expect(range).toHaveText('1-10 of 14');
      await expect(previous).toBeDisabled();
      await page.setViewportSize({ width: 320, height: 720 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
      await next.click();
      for (let total = 14; total > 10; total--) {
        await expect(range).toHaveText(`11-${total} of ${total}`);
        await expect(actions).toHaveCount(total - 10);
        await expect(next).toBeDisabled();
        await expect(previous).toBeEnabled();
        const name = `Asset ${total}`;
        const row = page.locator('main tbody tr').filter({ hasText: name }).locator('[data-row-actions]');
        await expect(row).toHaveRole('group');
        await expect(row).toHaveAttribute('aria-description', name);
        const remove = row.getByRole('button', { name: profiles ? 'Delete' : 'Delete watermark', exact: true });
        if (total === 14) {
          await expect(row.getByRole('link', { name: profiles ? 'Edit' : 'Edit Watermark', exact: true })).toBeVisible();
          if (!profiles) {
            const copy = row.getByRole('button', { name: 'Copy Watermark', exact: true });
            const copyDialog = page.locator('#watermark-copy-dialog');
            await copy.press('Enter');
            await expect(copyDialog.getByRole('textbox')).toHaveValue(`Copy of ${name}`);
            await copyDialog.getByRole('button', { name: 'Cancel' }).click();
            await expect(copy).toBeFocused();
          }
          await remove.press('Enter');
          const cancel = dialog.getByRole('button', { name: 'Cancel' });
          await expect(cancel).toBeFocused();
          await cancel.press('Enter');
          await expect(remove).toBeFocused();
        }
        await remove.press('Enter');
        await expect(dialog).toContainText(name);
        await confirm.click();
        await expect(row).toHaveCount(0);
      }
      await expect(range).toHaveText('1-10 of 10');
      await expect(actions).toHaveCount(10);
      await expect(next).toBeDisabled();
      await expect(previous).toBeDisabled();
      await expect(page.locator('main tbody')).toContainText(first);
      await expect(size).toHaveValue('10');
      if (!profiles) {
        await actions.first().getByRole('button', { name: 'Copy Watermark' }).click();
        const copyDialog = page.locator('#watermark-copy-dialog');
        await expect(copyDialog.getByRole('textbox')).toHaveValue(`Copy of ${first}`);
        await copyDialog.getByRole('textbox').fill(first);
        await copyDialog.getByRole('button', { name: 'Confirm' }).click();
        await expect(page.getByText(/Copy failed: .*name must be unique/i)).toBeVisible();
        await expect(copyDialog).toBeHidden();
        await expect(actions).toHaveCount(10);
        expect(db.prepare('SELECT COUNT(*) AS n FROM "ChannelWatermark"').get()?.n).toBe(10);
        await actions.first().getByRole('button', { name: 'Copy Watermark' }).click();
        await expect(copyDialog.getByRole('textbox')).toHaveValue(`Copy of ${first}`);
        await copyDialog.getByRole('textbox').fill('Copied asset');
        await copyDialog.getByRole('button', { name: 'Confirm' }).click();
        await expect(page).toHaveURL(/\/watermarks\/\d+$/);
        const copy = db.prepare('SELECT "Id" FROM "ChannelWatermark" WHERE "Name" = ?').get('Copied asset');
        expect(copy?.Id).toBe(Number(new URL(page.url()).pathname.split('/').pop()));
      }
      expect(errors).toEqual([]);
    } finally {
      db.close();
      await page.close();
    }
  });
}

for (const javaScriptEnabled of [false, true]) {
  test(`complete graphics and teletext lists retain mobile edit links (JavaScript ${javaScriptEnabled})`, async ({
    browser, isolatedWebHost: host,
  }) => {
    const page = await browser.newPage({
      baseURL: host.baseURL, javaScriptEnabled, viewport: { width: 320, height: 760 },
      reducedMotion: 'reduce', hasTouch: true,
    });
    const db = new DatabaseSync(host.databasePath);
    const open = async (path: string) => {
      await page.goto(path);
      if (javaScriptEnabled) await waitForHydration(page);
    };
    try {
      db.exec('PRAGMA busy_timeout = 10000');
      await page.request.post('/admin-api/settings/ui/save', {
        form: { language: 'de-de', is_dark_mode: String(!javaScriptEnabled) }, maxRedirects: 0,
      });
      await open('/graphics-elements');
      await expect(page.locator('[data-graphics-elements-empty]')).toBeVisible();
      const insert = db.prepare(`INSERT INTO "GraphicsElement" ("Name", "Kind", "Config")
        VALUES (?, 0, '{"kind":"image","image":"logo.png"}')`);
      for (let i = 0; i < 13; i++) insert.run(`Asset ${i}`);
      const last = insert.run('Z'.repeat(50)).lastInsertRowid;
      await open('/graphics-elements');
      await expect(page.locator('[data-graphics-element-row]')).toHaveCount(14);
      const edit = page.locator(`[data-graphics-element-row="${last}"] [data-graphics-element-edit]`);
      await expect(edit).toHaveAttribute('href', `/graphics-elements/${last}`);
      await edit.scrollIntoViewIfNeeded();
      await expect(edit).toBeInViewport({ ratio: 1 });
      await open('/teletext-elements');
      await expect(page.locator('[data-add-teletext-element]')).toHaveAttribute('href', '/teletext-elements/add');
      const upload = await page.request.post('/admin-api/teletext-elements/upload', {
        multipart: { file: { name: 'weather.tti', mimeType: 'text/plain',
          buffer: Buffer.from('DE,Weather\r\nPN,15000\r\nSC,0000\r\nPS,8000\r\nOL,4,%CITY%%%%%%%\r\n') } },
        maxRedirects: 0,
      });
      expect(upload.status()).toBe(303);
      const path = upload.headers().location.split('?')[0];
      await open('/teletext-elements');
      const row = page.locator('[data-teletext-element-row]');
      await expect(row.getByRole('img')).toBeVisible();
      await expect(row).toContainText('150');
      await expect(row).toContainText('TTI');
      const link = row.locator('[data-teletext-element-edit]');
      await expect(link).toHaveAttribute('href', path);
      await link.scrollIntoViewIfNeeded();
      await expect(link).toBeInViewport({ ratio: 1 });
      await link.tap();
      await expect(page).toHaveURL(new URL(path, host.baseURL).href);
      const deleted = await page.request.post(`/admin-api${path}/delete`, {
        form: { confirm: 'yes' }, maxRedirects: 0,
      });
      expect(deleted.status()).toBe(303);
      expect(deleted.headers().location).toBe('/teletext-elements?saved=deleted');
      await open(deleted.headers().location);
      await expect(page.locator('[data-teletext-elements-feedback]')).toBeVisible();
      await expect(row).toHaveCount(0);
    } finally {
      db.close();
      await page.close();
    }
  });
}
