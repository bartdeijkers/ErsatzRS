import { openHealthGroup } from './helpers/health';
import { expect, Page, test } from '@playwright/test';
import { DatabaseSync } from 'node:sqlite';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { dirname, join } from 'node:path';

const databasePath = process.env.E2E_DB_PATH ?? process.env.ERSATZRS_DB_PATH;

for (const javaScriptEnabled of [true, false]) {
  test(`subtitle encoding preflight and charset recovery (JavaScript ${javaScriptEnabled})`, async ({ browser, baseURL }, testInfo) => {
    test.skip(!databasePath, 'Requires the disposable E2E database.');
    const db = new DatabaseSync(databasePath!);
    db.exec('PRAGMA busy_timeout=10000; PRAGMA foreign_keys=ON;');
    const id = 7_138_000 + (testInfo.project.name === 'firefox' ? 100 : 0) + Number(javaScriptEnabled);
    const root = mkdtempSync(join(dirname(databasePath!), 'subtitle-encoding-'));
    const source = join(root, 'synthetic.nl.srt');
    const context = await browser.newContext({ baseURL, javaScriptEnabled, viewport: { width: 320, height: 800 } });
    const cleanup = () => {
      db.prepare('DELETE FROM "Channel" WHERE "Id"=?').run(id);
      db.prepare('DELETE FROM "MediaItem" WHERE "Id"=?').run(id);
      db.prepare('DELETE FROM "LibraryFolder" WHERE "Id"=?').run(id);
      db.prepare('DELETE FROM "LibraryPath" WHERE "Id"=?').run(id);
      db.prepare('DELETE FROM "Library" WHERE "Id"=?').run(id);
      db.prepare('DELETE FROM "MediaSource" WHERE "Id"=?').run(id);
    };
    try {
      cleanup();
      writeFileSync(source, Buffer.from('1\n00:00:00,000 --> 00:00:03,000\ncaf\xe9\n', 'latin1'));
      const profile = db.prepare('SELECT "Id" FROM "FFmpegProfile" ORDER BY "Id" LIMIT 1').get() as { Id: number };
      db.prepare('INSERT INTO "MediaSource" ("Id") VALUES (?)').run(id);
      db.prepare('INSERT INTO "LocalMediaSource" ("Id") VALUES (?)').run(id);
      db.prepare('INSERT INTO "Library" ("Id","MediaKind","MediaSourceId") VALUES (?,1,?)').run(id,id);
      db.prepare('INSERT INTO "LocalLibrary" ("Id") VALUES (?)').run(id);
      db.prepare('INSERT INTO "LibraryPath" ("Id","LibraryId","Path") VALUES (?,?,?)').run(id,id,root);
      db.prepare('INSERT INTO "LibraryFolder" ("Id","LibraryPathId","Path") VALUES (?,?,?)').run(id,id,root);
      db.prepare('INSERT INTO "MediaItem" ("Id","LibraryPathId","State") VALUES (?,?,0)').run(id,id);
      db.prepare('INSERT INTO "Movie" ("Id") VALUES (?)').run(id);
      db.prepare('INSERT INTO "MovieMetadata" ("Id","MovieId","MetadataKind","DateAdded","DateUpdated","Title") VALUES (?,?,0,?,?,?)').run(id,id,'2026-01-01','2026-01-01','Synthetic subtitle encoding');
      db.prepare('INSERT INTO "MediaVersion" ("Id","MovieId","DateAdded","DateUpdated","Duration","Height","Width","VideoScanKind") VALUES (?,?,?, ?,\'00:01:00\',180,320,0)').run(id,id,'2026-01-01','2026-01-01');
      db.prepare('INSERT INTO "MediaFile" ("Id","LibraryFolderId","MediaVersionId","Path","PathHash") VALUES (?,?,?,?,?)').run(id,id,id,join(root,'synthetic.mkv'),String(id));
      db.prepare('INSERT INTO "Subtitle" ("MovieMetadataId","SubtitleKind","StreamIndex","Codec","Path","Default","Forced","DateAdded","DateUpdated") VALUES (?,1,0,\'subrip\',?,0,0,?,?)').run(id,source,'2026-01-01','2026-01-01');
      db.prepare('INSERT INTO "Channel" ("Id","Number","Name","FFmpegProfileId","IdleBehavior","MusicVideoCreditsMode","PlayoutMode","PlayoutSource","SongVideoMode","SortNumber","StreamSelectorMode","StreamingMode","SubtitleMode","TranscodeMode","UniqueId") VALUES (?,?,?,?,0,0,0,0,0,?,0,0,3,0,?)').run(id,String(id),'Synthetic subtitle encoding',profile.Id,id,String(id));
      db.prepare('INSERT INTO "Playout" ("Id","ChannelId","ScheduleKind","Seed") VALUES (?,?,0,0)').run(id,id);
      const now = Date.now();
      db.prepare('INSERT INTO "PlayoutItem" ("PlayoutId","MediaItemId","DisableWatermarks","FillerKind","Finish","GuideGroup","InPoint","OutPoint","Start") VALUES (?,?,0,0,?,0,\'00:00:00\',\'00:01:00\',?)').run(id,id,new Date(now+3_600_000).toISOString(),new Date(now).toISOString());
      const page = await context.newPage();
      const errors: string[] = [];
      page.on('pageerror', error => errors.push(error.message));
      for (const [language,title,refresh,warning] of [
        ['en-us','Subtitle encoding','Refresh','1 unreadable or uncertain source(s)'],
        ['nl','Tekencodering van ondertitels','Vernieuwen','1 onleesbare bronnen'],
      ]) {
        rmSync(`${source}.charset`, { force: true });
        expect((await page.request.post('/admin-api/settings/ui/save',{ form:{ language,is_dark_mode:'true' }, maxRedirects:0 })).status()).toBe(303);
        expect((await page.request.post('/admin-api/system/health/refresh',{maxRedirects:0})).status()).toBe(303);
        await page.goto('/system/health');
        if (javaScriptEnabled) await hydrated(page);
        const inlineStyles = page.locator('[style], style');
        await expect(inlineStyles).toHaveCount(0);
        const searchIcon = page.locator('form[role="search"] svg');
        await expect(searchIcon).toBeVisible();
        await expect.poll(() => searchIcon.locator('use').evaluate(use => (use as SVGGraphicsElement).getBBox().width)).toBeGreaterThan(0);
        const table = page.locator('[data-health-group="Warning"]').getByRole('table', { name: language === 'nl' ? 'Resultaten per controle' : 'Check results' });
        const row = page.getByRole('row').filter({ has: page.getByRole('rowheader', { name: title, exact: true }) });
        await expect(row.getByRole('cell', { name: language === 'nl' ? 'Waarschuwing' : 'Warning', exact: true })).toBeVisible();
        await expect(row).toContainText(warning);
        await expect(row).toContainText('.charset');
        for (const width of [1440, 320]) {
          await page.setViewportSize({ width, height: 800 });
          await expect(table.getByRole('columnheader')).toHaveCount(3);
          await expect(row.getByRole('rowheader')).toHaveCount(1);
          const layout = await table.evaluate(element => {
            const statusCells = element.querySelectorAll('tr > :nth-child(2)');
            const singleLineStatus = Array.from(statusCells).every(cell => {
              const range = document.createRange();
              range.selectNodeContents(cell);
              return range.getClientRects().length === 1
                && range.getBoundingClientRect().top - cell.getBoundingClientRect().top
                  < parseFloat(getComputedStyle(cell).paddingTop) + range.getBoundingClientRect().height * 0.7;
            });
            const bounds = element.getBoundingClientRect();
            const checkWidth = element.querySelector('th')!.getBoundingClientRect().width;
            return {
              singleLineStatus,
              fits: bounds.left >= 0 && bounds.right <= document.documentElement.clientWidth
                && Array.from(element.querySelectorAll('th, td')).every(cell => cell.scrollWidth <= cell.clientWidth + 1),
              checkShare: checkWidth / bounds.width,
              messageShare: element.querySelector('tbody tr > :last-child')!.getBoundingClientRect().width / bounds.width,
            };
          });
          expect(layout.singleLineStatus).toBe(true);
          expect(layout.fits).toBe(true);
          if (width === 1440) expect(layout.checkShare).toBeGreaterThan(0.20);
          else expect(layout.messageShare).toBeGreaterThan(0.95);
          expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 2)).toBe(true);
        }
        await row.screenshot({path:testInfo.outputPath(`subtitle-encoding-${language}.png`), caret:'initial'});
        writeFileSync(`${source}.charset`,'windows-1252\n');
        const refreshed = page.waitForResponse(response => response.request().method()==='POST' && response.url().includes(javaScriptEnabled?'/admin-api/refresh_health_snapshot':'/admin-api/system/health/refresh'));
        await page.getByRole('button',{ name:refresh,exact:true }).click();
        expect((await refreshed).status()).toBe(javaScriptEnabled?200:303);
        await openHealthGroup(page, 'Pass');
        await expect(row.getByRole('cell', { name: language === 'nl' ? 'Geslaagd' : 'Pass', exact: true })).toBeVisible();
        await expect(inlineStyles).toHaveCount(0);
        await expect(row).not.toContainText(warning);
        const snapshot = db.prepare('SELECT "Value" FROM "ConfigElement" WHERE "Key"=\'health.results\'').get() as { Value:string };
        expect((JSON.parse(snapshot.Value) as { title:string;status:string }[]).find(result=>result.title==='Subtitle Encoding')?.status).toBe('Pass');
      }
      expect(errors).toEqual([]);
    } finally {
      cleanup(); db.close(); rmSync(root,{recursive:true,force:true}); await context.close();
    }
  });
}

// Row250: expose incomplete filesystem repair through the existing Health flow.
for (const javaScriptEnabled of [true, false]) {
  for (const isDarkMode of [true, false]) {
    test(`subtitle cache repair health (JavaScript ${javaScriptEnabled}, dark ${isDarkMode})`, async ({ browser, baseURL }, testInfo) => {
      test.skip(!databasePath, 'Requires the disposable E2E database.');
      const database = new DatabaseSync(databasePath!);
      database.exec('PRAGMA busy_timeout=10000;');
      const key = 'ffmpeg.subtitle_cache_nul_repair_pending';
      const original = database.prepare('SELECT "Value" FROM "ConfigElement" WHERE "Key"=?').get(key) as { Value: string } | undefined;
      const context = await browser.newContext({ baseURL, javaScriptEnabled, viewport: { width: 320, height: 800 } });
      const write = (value: string) => database.prepare('INSERT OR REPLACE INTO "ConfigElement" ("Key","Value") VALUES (?,?)').run(key, value);
      try {
        const page = await context.newPage();
        const errors: string[] = [];
        page.on('pageerror', error => errors.push(error.message));
        page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
        for (const [language, refresh, message] of [
          ['en-us', 'Refresh', 'Subtitle cache repair has not finished. Some cached subtitles may not display. Automatic cache maintenance will retry. If this warning persists, check write access to the subtitle cache and available disk space.'],
          ['nl', 'Vernieuwen', 'Het herstellen van de ondertitelcache is nog niet afgerond. Sommige ondertitels in de cache worden mogelijk niet weergegeven. Het automatische cacheonderhoud probeert het opnieuw. Blijft deze waarschuwing staan, controleer dan de schrijftoegang tot de ondertitelcache en de beschikbare schijfruimte.'],
        ]) {
          write('true');
          expect((await page.request.post('/admin-api/settings/ui/save', { form: { is_dark_mode: String(isDarkMode), language }, maxRedirects: 0 })).status()).toBe(303);
          expect((await page.request.post('/admin-api/system/health/refresh', { maxRedirects: 0 })).status()).toBe(303);
          await page.goto('/system/health');
          if (javaScriptEnabled) await hydrated(page);
          const row = page.getByRole('row').filter({ hasText: message });
          await expect(row).toBeVisible();
          const disclosure = row.locator('td details');
          const summary = disclosure.locator('summary');
          await expect(summary).toHaveText(message.split('. ')[0] + '.');
          await expect(disclosure.locator('div')).toBeHidden();
          await summary.focus();
          await page.keyboard.press('Enter');
          await expect(disclosure.locator('div')).toBeVisible();
          await expect(disclosure).toHaveText(message);
          expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 2)).toBe(true);
          const stored = () => {
            const snapshot = database.prepare('SELECT "Value" FROM "ConfigElement" WHERE "Key"=?').get('health.results') as { Value: string };
            return (JSON.parse(snapshot.Value) as { title: string; status: string }[]).find(result => result.title === 'Subtitle Cleanup');
          };
          expect(stored()?.status).toBe('Warning');
          await row.screenshot({ path: testInfo.outputPath(`subtitle-cache-health-${language}.png`) });
          write('false');
          const refreshed = page.waitForResponse(response => response.request().method() === 'POST' && response.url().includes(
            javaScriptEnabled ? '/admin-api/refresh_health_snapshot' : '/admin-api/system/health/refresh',
          ));
          await page.getByRole('button', { name: refresh, exact: true }).click();
          expect((await refreshed).status()).toBe(javaScriptEnabled ? 200 : 303);
          await expect(row).not.toBeVisible();
          expect(stored()?.status).toBe('Pass');
          expect(database.prepare('SELECT "Value" FROM "ConfigElement" WHERE "Key"=?').get(key)).toEqual({ Value: 'false' });
        }
        expect(errors).toEqual([]);
      } finally {
        if (original) write(original.Value);
        else database.prepare('DELETE FROM "ConfigElement" WHERE "Key"=?').run(key);
        await context.request.post('/admin-api/settings/ui/save', { form: { is_dark_mode: 'true', language: 'en-us' }, maxRedirects: 0 });
        await context.request.post('/admin-api/system/health/refresh', { maxRedirects: 0 });
        database.close();
        await context.close();
      }
    });
  }
}

async function hydrated(page: Page): Promise<void> {
  await page.waitForFunction(
    () => (window as Window & { __ersatzrs_hydrated?: boolean }).__ersatzrs_hydrated === true,
    undefined,
    { timeout: 15_000 },
  );
}

// These fixtures belong only to the disposable E2E database. Browser projects
// run serially because the health snapshot is intentionally shared by the host.
test.describe('shared health results', () => {
  for (const javaScriptEnabled of [true, false]) {
    test(`refresh publishes current media state (JavaScript ${javaScriptEnabled})`, async ({ browser, baseURL }, testInfo) => {
      test.skip(!databasePath, 'Requires the disposable E2E database.');
      const database = new DatabaseSync(databasePath!);
      database.exec('PRAGMA busy_timeout=10000; PRAGMA foreign_keys=ON;');
      const id = 7_136_000 + (testInfo.project.name === 'firefox' ? 100 : 0) + Number(javaScriptEnabled);
      const context = await browser.newContext({ baseURL, javaScriptEnabled });
      const cleanup = () => {
        database.prepare('DELETE FROM "MediaItem" WHERE "Id" = ?').run(id);
        database.prepare('DELETE FROM "LibraryPath" WHERE "Id" = ?').run(id);
        database.prepare('DELETE FROM "Library" WHERE "Id" = ?').run(id);
        database.prepare('DELETE FROM "MediaSource" WHERE "Id" = ?').run(id);
      };
      try {
        cleanup();
        database.prepare('INSERT INTO "MediaSource" ("Id") VALUES (?)').run(id);
        database.prepare('INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId") VALUES (?, ?, 1, ?)').run(id, 'Synthetic health refresh', id);
        database.prepare('INSERT INTO "LibraryPath" ("Id", "Path", "LibraryId") VALUES (?, ?, ?)').run(id, '/synthetic-health-refresh', id);
        database.prepare('INSERT INTO "MediaItem" ("Id", "LibraryPathId", "State") VALUES (?, ?, 0)').run(id, id);
        const page = await context.newPage();
        const errors: string[] = [];
        page.on('pageerror', error => errors.push(error.message));
        page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
        await page.request.post('/admin-api/settings/ui/save', { form: { is_dark_mode: 'true', language: 'en-us' }, maxRedirects: 0 });
        const baseline = await page.request.post('/admin-api/system/health/refresh', { maxRedirects: 0 });
        expect(baseline.status()).toBe(303);
        await page.goto('/system/health');
        await expect(page).toHaveTitle('Health Checks | ErsatzRS');
        await page.keyboard.press('Tab');
        await expect(page.getByRole('link', { name: 'Skip to main content' })).toBeFocused();
        await page.keyboard.press('Enter');
        await expect(page.getByRole('main')).toBeFocused();
        const automatic = page.getByRole('checkbox', { name: 'Update automatically after a media scan' });
        const row = page.getByRole('row').filter({ has: page.getByRole('rowheader', { name: 'File not found', exact: true }) });
        await expect(page.locator('[data-health-group="Pass"]')).not.toHaveAttribute('open', '');
        await openHealthGroup(page, 'Pass');
        // The check aggregates the entire shared library. Other missing files
        // must remain warnings when our item recovers.
        const group = database.prepare('SELECT 1 FROM "MediaItem" WHERE "State" = 1 LIMIT 1').get() ? 'Warning' : 'Pass';
        const baselineHeader = page.locator(`[data-health-group="${group}"] th[scope="row"]`).filter({ hasText: 'File not found' });
        await expect(baselineHeader).toHaveCount(1);
        await expect(row).toBeVisible();
        await expect(row).not.toContainText(`MediaItem ${id}`);
        const [baselineText] = await row.allTextContents();
        if (javaScriptEnabled) {
          await hydrated(page);
          expect(errors).toEqual([]);
          // Establish the revision baseline before pausing automatic updates.
          await page.waitForResponse(response => response.url().includes('/admin-api/media_state_revision') && response.ok());
          await automatic.uncheck();
        } else {
          await expect(automatic).toHaveCount(0);
        }
        database.prepare('UPDATE "MediaItem" SET "State" = 1 WHERE "Id" = ?').run(id);
        if (!javaScriptEnabled) {
          // Ordinary navigation must reuse the completed cache.
          await page.reload();
          await openHealthGroup(page, 'Pass');
          await expect(row).not.toContainText(`MediaItem ${id}`);
        }
        const refreshed = page.waitForResponse(response => response.request().method() === 'POST' && response.url().includes(
          javaScriptEnabled ? '/admin-api/refresh_health_snapshot' : '/admin-api/system/health/refresh',
        ));
        await page.getByRole('button', { name: 'Refresh', exact: true }).click();
        expect((await refreshed).status()).toBe(javaScriptEnabled ? 200 : 303);
        await expect(row).toContainText(`MediaItem ${id}`);
        await expect(page.getByRole('button', { name: 'Refresh', exact: true })).toBeEnabled();
        const stored = database.prepare('SELECT "Value" FROM "ConfigElement" WHERE "Key" = ?').get('health.results') as { Value: string };
        expect(stored.Value).toContain(`MediaItem ${id}`);
        if (javaScriptEnabled) {
          await expect(automatic).not.toBeChecked();
          await automatic.check();
          // Let the poll observe the missing state before simulating recovery;
          // a 0 -> 1 -> 0 change between polls has no different revision token.
          await page.waitForResponse(response => response.url().includes('/admin-api/media_state_revision') && response.ok());
          database.prepare('UPDATE "MediaItem" SET "State" = 0 WHERE "Id" = ?').run(id);
          await expect(baselineHeader).toHaveCount(1);
          if (group === 'Pass') await openHealthGroup(page, 'Pass');
          await expect(row).toHaveText(baselineText);
          await page.getByRole('button', { name: 'Refresh', exact: true }).click();
          await page.goto('/system/logs');
          await hydrated(page);
          await page.goto('/system/health');
          await hydrated(page);
          await expect(page.getByRole('button', { name: 'Refresh', exact: true })).toBeEnabled();
        }
        await page.request.post('/admin-api/settings/ui/save', {
          form: { is_dark_mode: 'true', language: 'nl' }, maxRedirects: 0,
        });
        await page.goto('/system/health');
        await expect(page.getByRole('button', { name: 'Vernieuwen', exact: true })).toBeVisible();
        await expect(page.getByText('Resultaten worden vijf minuten bewaard.', { exact: false })).toBeVisible();
        expect(errors).toEqual([]);
        await page.screenshot({ path: `test-results/health-refresh-${testInfo.project.name}-${javaScriptEnabled}.png`, fullPage: true });
      } finally {
        try {
          cleanup();
          await context.request.post('/admin-api/system/health/refresh', { maxRedirects: 0 });
          await context.request.post('/admin-api/settings/ui/save', {
            form: { is_dark_mode: 'true', language: 'en-us' }, maxRedirects: 0,
          });
        } finally {
          database.close();
          await context.close();
        }
      }
    });
  }
});

// ADR 0106: incompatible AV1 channel settings need actionable, localized guidance.
for (const javaScriptEnabled of [true, false]) {
  test(`AV1 output health guidance (JavaScript ${javaScriptEnabled})`, async ({ browser, baseURL }) => {
    test.skip(!databasePath, 'Requires the disposable E2E database.');
    const database = new DatabaseSync(databasePath!);
    database.exec('PRAGMA busy_timeout=10000;');
    const original = database.prepare(`SELECT c."Id", c."FFmpegProfileId", c."StreamingMode",
      c."StreamingEngine", c."IsEnabled", p."VideoFormat", p."TranscodeVideo"
      FROM "Channel" c JOIN "FFmpegProfile" p ON p."Id"=c."FFmpegProfileId"
      ORDER BY c."Id" LIMIT 1`).get() as Record<string, number>;
    expect(original).toBeTruthy();
    const context = await browser.newContext({ baseURL, javaScriptEnabled });
    try {
      database.prepare('UPDATE "FFmpegProfile" SET "VideoFormat"=4,"TranscodeVideo"=1 WHERE "Id"=?').run(original.FFmpegProfileId);
      database.prepare('UPDATE "Channel" SET "StreamingEngine"=0,"StreamingMode"=1,"IsEnabled"=1 WHERE "Id"=?').run(original.Id);
      const page = await context.newPage();
      const errors: string[] = [];
      page.on('pageerror', error => errors.push(error.message));
      page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
      expect((await page.request.post('/admin-api/system/health/refresh', { maxRedirects: 0 })).status()).toBe(303);
      for (const [language, message] of [
        ['en-us', 'AV1 output requires native HLS. Change the channel engine/mode or select H.264/HEVC in its FFmpeg profile.'],
        ['nl', 'AV1-uitvoer vereist native HLS. Wijzig de engine/modus van het kanaal of kies H.264/HEVC in het FFmpeg-profiel.'],
      ]) {
        await page.request.post('/admin-api/settings/ui/save', { form: { is_dark_mode: 'true', language }, maxRedirects: 0 });
        await page.goto('/system/health');
        await expect(page.getByText(message, { exact: true })).toBeVisible();
        if (javaScriptEnabled) {
          await page.waitForFunction(() => (window as Window & { __ersatzrs_hydrated?: boolean }).__ersatzrs_hydrated === true);
        }
        expect(errors).toEqual([]);
      }
      expect(database.prepare('SELECT "VideoFormat" FROM "FFmpegProfile" WHERE "Id"=?').get(original.FFmpegProfileId)).toEqual({ VideoFormat: 4 });
    } finally {
      database.prepare('UPDATE "FFmpegProfile" SET "VideoFormat"=?,"TranscodeVideo"=? WHERE "Id"=?').run(original.VideoFormat, original.TranscodeVideo, original.FFmpegProfileId);
      database.prepare('UPDATE "Channel" SET "StreamingMode"=?,"StreamingEngine"=?,"IsEnabled"=? WHERE "Id"=?').run(original.StreamingMode, original.StreamingEngine, original.IsEnabled, original.Id);
      await context.request.post('/admin-api/settings/ui/save', { form: { is_dark_mode: 'true', language: 'en-us' }, maxRedirects: 0 });
      database.close();
      await context.close();
    }
  });
}
