import { expect, type Page } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { waitForHydration } from './hydration';
import { test } from './isolated-web-host';

function database<T>(path: string, operation: (db: DatabaseSync) => T): T {
  const db = new DatabaseSync(path);
  try {
    db.exec('PRAGMA busy_timeout=10000; PRAGMA foreign_keys=ON;');
    return operation(db);
  } finally { db.close(); }
}

async function openLibrary(page: Page, path: string) {
  database(path, db => {
    db.exec('BEGIN IMMEDIATE');
    const channel = db.prepare(`INSERT INTO Channel (
      Id,UniqueId,Number,SortNumber,Name,"Group",FFmpegProfileId,StreamingMode,
      StreamSelectorMode,PlayoutSource,PlayoutMode,TranscodeMode,IdleBehavior,
      MusicVideoCreditsMode,SongVideoMode,SubtitleMode,IsEnabled,ShowInEpg,TeletextEnabled
    ) VALUES (?, ?, ?, ?, ?, 'Studio', (SELECT MIN(Id) FROM FFmpegProfile), 5,0,0,0,0,0,0,0,0,1,1,1)`);
    for (const id of [41, 42]) channel.run(id, randomUUID(), String(id), id, `Studio ${id}`);
    const teletext = db.prepare(`INSERT INTO TeletextElement (
      Id,Name,SourceFormat,SourceFileName,Document,PageNumber,SubpageCount,CycleSeconds,Bindings,Revision,UpdatedAt
    ) VALUES (?, ?, 1, 'source.tti', ?, ?, 1, 10, '[]', 1, '2026-01-01')`);
    for (const [index, name] of ['News', 'Weather', 'Local news', 'Local weather'].entries()) {
      const number = 0x100 + index % 2;
      teletext.run(index + 1, name, Buffer.from(`PN,${number.toString(16)}00\r\n`), number);
    }
    db.exec('INSERT INTO ChannelTeletextElement(ChannelId, TeletextElementId) VALUES (42,3), (42,4)');
    const graphic = db.prepare('INSERT INTO GraphicsElement(Id,Name,Kind,Path,ZIndex,Config) VALUES (?,?,?,?,1,?)');
    graphic.run(51, 'Caption', 1, 'text/caption.yml', JSON.stringify({
      kind: 'text', text: 'Today', renderer: 'drawvg', width_percent: 72.5,
      drawtext: { font_file: null, refresh_interval_milliseconds: 1000, reload_interval_frames: 1 },
      text_fit: 'Wrap', text_align: 'Center', base_style: '', include_fonts_from: null, styles: [],
    }));
    db.exec("INSERT INTO GraphicsElement(Id,Name,Kind,Path,ZIndex,Config) SELECT 53,Name,Kind,'text/second.yml',ZIndex,json_set(Config,'$.text','Tomorrow') FROM GraphicsElement WHERE Id=51");
    graphic.run(52, 'Missing logo', 0, 'image/absent.yml', JSON.stringify({ kind: 'image', image: 'absent.png' }));
    db.exec('COMMIT');
  });
  const language = await page.request.post('/admin-api/settings/ui/save', {
    form: { language: 'en-us', is_dark_mode: 'true' }, maxRedirects: 0,
  });
  expect(language.status()).toBe(303);
  await page.goto('/element-groups');
  await waitForHydration(page);
  await expect(page.locator('[data-element-groups]')).toBeVisible();
  await expect(page.locator('[data-action="new"]')).toBeVisible();
}

function channelPages(path: string) {
  return database(path, db => db.prepare(`
    SELECT c.ChannelId, c.TeletextElementId, COALESCE(c.PageNumber, e.PageNumber) AS Page, c.IsGroupOwned
    FROM ChannelTeletextElement c JOIN TeletextElement e ON e.Id = c.TeletextElementId
    ORDER BY c.ChannelId, c.TeletextElementId`).all().map(row => Object.values(row)));
}

const localPages = [[42, 3, 0x100, 0], [42, 4, 0x101, 0]];

test('review two channel links, retain local pages and export the group after restart', async ({ browser, isolatedWebHost: host }) => {
  test.setTimeout(120_000);
  const page = await browser.newPage({ baseURL: host.baseURL });
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await openLibrary(page, host.databasePath);
    const panel = page.locator('#gpanel');
    const row = page.locator('[data-group-id="1"]');
    await page.locator('[data-action="new"]').click();
    await panel.locator('#groupName').fill('Evening');
    await panel.locator('[data-kind="teletext"][value="1"]').check();
    await panel.locator('[data-kind="teletext"][value="2"]').check();
    await panel.locator('#elementQuery').fill('Caption');
    await expect(panel.locator('[data-kind="graphics"][value="51"]')).toHaveAccessibleName(/Caption #51/);
    await expect(panel.locator('[data-kind="graphics"][value="53"]')).toHaveAccessibleName(/Caption #53/);
    await panel.locator('[data-kind="graphics"][value="51"]').check();
    await panel.locator('[data-action="save"]').click();
    await expect(row).toContainText('Evening');
    await page.locator('[data-action="link-recent"]').click();
    await panel.locator('input[name="channel"][value="41"]').check();
    await panel.locator('input[name="channel"][value="42"]').check();
    await panel.locator('[data-action="preview"]').click();
    const first = panel.locator('#collision-42-1');
    const second = panel.locator('#collision-42-2');
    const apply = panel.locator('[data-action="apply"]');
    await expect(first).toHaveAccessibleName(/News.*42 · Studio 42/);
    await expect(first).toHaveValue('');
    await expect(second).toHaveValue('');
    await expect(apply).toBeDisabled();
    await first.focus();
    await first.selectOption('skip');
    await expect(panel.locator('[data-impact-channel="42"]')).toContainText('Skipped');
    await expect(first).toBeFocused();
    await expect(second).toBeDisabled();
    await expect(apply).toBeEnabled();
    await first.selectOption('110');
    await expect(second).toBeEnabled();
    await expect(apply).toBeDisabled();
    await second.selectOption('111');
    await expect(apply).toBeEnabled();
    await expect(panel.locator('[data-impact-channel="42"]')).toContainText(/110.*111/);
    expect(channelPages(host.databasePath)).toEqual(localPages);
    await apply.click();
    await expect(panel).not.toBeVisible();
    await expect(page.locator('#feedback')).toContainText('Evening');
    const linked = [
      [41, 1, 0x100, 1], [41, 2, 0x101, 1], [42, 1, 0x110, 1], [42, 2, 0x111, 1], ...localPages,
    ];
    expect(channelPages(host.databasePath)).toEqual(linked);

    await host.restart();
    await page.reload();
    await waitForHydration(page);
    expect(channelPages(host.databasePath)).toEqual(linked);
    for (const id of [41, 42]) {
      await expect(row).toContainText(`Studio ${id}`);
      await expect(page.locator(`[data-action="publish"][href="/channels/${id}/teletext"]`)).toBeVisible();
    }
    const noScript = await browser.newPage({ baseURL: host.baseURL, javaScriptEnabled: false });
    try {
      await noScript.goto('/element-groups');
      await expect(noScript.locator('[data-group-id="1"] strong').filter({ hasText: 'Evening' })).toBeVisible();
      await expect(noScript.locator('a[href*="/element-groups/1/export"]')).toHaveCount(0);
    } finally { await noScript.close(); }

    await page.setViewportSize({ width: 320, height: 568 });
    await expect(row).toBeVisible();
    await row.locator('[data-action="edit"]').click();
    await expect(panel.locator('[data-action="delete"]')).toBeHidden();
    await panel.locator('[data-action="cancel"]').click();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
    await row.locator('[data-action="export"]').click();
    await expect(panel).toContainText('Caption');
    await expect(panel).toContainText('Weather');
    expect(await panel.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    const downloading = page.waitForEvent('download');
    await panel.locator('a[data-action="download"]').click();
    const download = await downloading;
    expect(download.suggestedFilename()).toBe('element-group-1-evening.zip');
    const archive = readFileSync(await download.path());
    expect(archive.subarray(0, 4)).toEqual(Buffer.from([0x50, 0x4b, 3, 4]));
    for (const file of ['manifest.json', 'teletext/page-1.tti', 'teletext/page-2.tti']) {
      expect(archive.includes(file)).toBe(true);
    }
    await panel.locator('[data-action="cancel"]').click();
    await row.locator('[data-action="link"]').click();
    await panel.locator('input[name="channel"][value="42"]').uncheck();
    await panel.locator('[data-action="preview"]').click();
    await apply.click();
    await expect(panel).not.toBeVisible();
    expect(channelPages(host.databasePath)).toEqual([linked[0], linked[1], ...localPages]);
    await expect(page.locator('[data-action="publish"]')).toHaveCount(1);
    await row.locator('[data-action="link"]').click();
    const last = panel.locator('input[name="channel"][value="41"]');
    await last.uncheck();
    await panel.locator('[data-action="preview"]').click();
    await panel.locator('[data-action="back"]').click();
    await expect(last).not.toBeChecked();
    expect(channelPages(host.databasePath)).toEqual([linked[0], linked[1], ...localPages]);
    await panel.locator('[data-action="preview"]').click();
    await apply.click();
    await expect(panel).not.toBeVisible();
    expect(channelPages(host.databasePath)).toEqual(localPages);
    await expect(page.locator('[data-action="publish"]')).toHaveCount(0);
    expect(errors).toEqual([]);
  } finally { await page.close(); }
});

test('block stale approvals, duplicate pages and missing graphic resources', async ({ browser, isolatedWebHost: host }) => {
  test.setTimeout(90_000);
  const page = await browser.newPage({ baseURL: host.baseURL });
  try {
    await openLibrary(page, host.databasePath);
    const panel = page.locator('#gpanel');
    const alert = panel.getByRole('alert');
    await page.locator('[data-action="new"]').click();
    await panel.locator('#groupName').fill('Bulletin');
    await panel.locator('[data-kind="teletext"][value="1"]').check();
    await panel.locator('[data-kind="teletext"][value="3"]').check();
    await panel.locator('[data-action="save"]').click();
    await expect(alert).toContainText('one teletext page per page number');
    await panel.locator('[data-kind="teletext"][value="3"]').uncheck();
    await panel.locator('[data-action="save"]').click();
    await page.locator('[data-action="link-recent"]').click();
    await panel.locator('input[name="channel"][value="41"]').check();
    database(host.databasePath, db => db.exec("UPDATE Channel SET Name='New name' WHERE Id=41"));
    await panel.locator('[data-action="preview"]').click();
    await expect(alert).toContainText('Reload');
    await expect(panel.locator('[data-action="apply"]')).not.toBeVisible();
    await page.reload();
    await waitForHydration(page);
    await page.locator('[data-action="new"]').click();
    await panel.locator('#groupName').fill(' BULLETIN ');
    await panel.locator('[data-kind="graphics"][value="52"]').check();
    await panel.locator('[data-action="save"]').click();
    await expect(alert).toContainText('already exists');
    await panel.locator('#groupName').fill('Station IDs');
    await panel.locator('[data-action="save"]').click();
    const missing = page.locator('[data-group-id]').filter({ hasText: 'Station IDs' });
    await expect(missing).toContainText('Missing file');
    await missing.locator('[data-action="export"]').click();
    await expect(panel.getByText('Export blocked', { exact: true })).toBeVisible();
    await expect(panel.getByRole('button', { name: 'Download ZIP' })).toBeDisabled();
    await expect(panel.locator('a[data-action="download"]')).not.toBeVisible();
    await panel.locator('[data-action="cancel"]').click();
    await missing.locator('[data-action="link"]').click();
    await panel.locator('input[name="channel"][value="41"]').check();
    await panel.locator('[data-action="preview"]').click();
    await expect(panel.locator('#impact')).toBeVisible();
    await expect(panel.locator('[data-action="apply"]')).toBeDisabled();
    expect(channelPages(host.databasePath)).toEqual(localPages);
    expect(database(host.databasePath, db => db.prepare('SELECT * FROM ElementGroupChannel').all())).toEqual([]);
    await panel.locator('[data-action="back"]').click();
    await panel.locator('[data-action="cancel"]').click();
    const bulletin = page.locator('[data-group-id]').filter({ hasText: 'Bulletin' });
    await bulletin.locator('[data-action="edit"]').click();
    await panel.locator('[data-action="delete"]').click();
    await expect(panel).toContainText('Library elements and pending publications will be kept.');
    await panel.locator('[data-action="back"]').click();
    await expect(panel.locator('#groupName')).toHaveValue('Bulletin');
    await panel.locator('[data-action="delete"]').click();
    await panel.locator('[data-action="confirm-delete"]').click();
    await expect(panel).not.toBeVisible();
    await expect(bulletin).toHaveCount(0);
    expect(database(host.databasePath, db => db.prepare('SELECT Id FROM TeletextElement').all())).toHaveLength(4);
  } finally { await page.close(); }
});
