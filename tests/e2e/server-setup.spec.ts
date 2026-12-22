import { expect } from '@playwright/test';
import { mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { waitForHydration } from './hydration';
import { test } from './isolated-web-host';

// The shared editor suite has a channel fixture. Setup needs a genuinely new host.
test('setup keeps the focused selection made while hydration is pending', async ({
  browser, isolatedWebHost: host,
}) => {
  const page = await browser.newPage({ baseURL: host.baseURL, viewport: { width: 390, height: 800 } });
  let release!: () => void;
  const held = new Promise<void>(resolve => { release = resolve; });
  await page.route('**/pkg/*.wasm', async route => {
    await held;
    await route.continue();
  });
  try {
    await page.goto('/', { waitUntil: 'domcontentloaded' });
    const language = page.locator('dialog[open] select[name="language"]');
    await language.focus();
    await language.selectOption('nl');
    await expect(language).toBeFocused();
    expect(await language.evaluate(el => el.closest('dialog')!.matches(':modal'))).toBe(false);
    release();
    await waitForHydration(page);
    await expect(page.locator('dialog:modal')).toBeVisible();
    await expect(language).toHaveValue('nl');
    await expect(language).toBeFocused();
  } finally {
    release();
    await page.close();
  }
});

for (const javaScriptEnabled of [true, false]) {
  test(`server setup saves libraries without programming a channel (JavaScript ${javaScriptEnabled})`,
    async ({ browser, isolatedWebHost: host }, info) => {
      test.setTimeout(180_000);
      const context = await browser.newContext({
        baseURL: host.baseURL, javaScriptEnabled, viewport: { width: 1920, height: 1080 },
      });
      const page = await context.newPage();
      page.setDefaultTimeout(15_000);
      const errors: string[] = [];
      page.on('pageerror', e => errors.push(e.message));
      const setup = page.locator('[data-setup]');
      const dialog = page.locator('dialog[aria-labelledby="setup-title"]');
      const resume = page.locator('#setup-resume');
      const expectStep = async (position: string) => {
        await expect(setup).toHaveAttribute('data-setup', position);
        await expect(dialog).toHaveAccessibleName('Setting up ErsatzRS');
        await expect(dialog).toBeVisible();
        await expect.poll(() => dialog.evaluate(element => element.matches(':modal')))
          .toBe(javaScriptEnabled);
        if (javaScriptEnabled) await expect(dialog.locator('#setup-title')).toBeFocused();
      };
      const ready = async () => {
        if (javaScriptEnabled) await waitForHydration(page);
        expect(new URL(page.url()).searchParams.has('setup-error')).toBe(false);
      };
      const submit = async (intent: string) => {
        await page.locator(`button[name="intent"][value="${intent}"]`).click();
        await ready();
      };
      const capture = async (name: string) => {
        if (!javaScriptEnabled) return;
        await setup.screenshot({ path: info.outputPath(name + '.png') });
        await page.screenshot({ path: info.outputPath(name + '-screen.png') });
      };
      const verifyLineup = (configured: boolean) => {
        const db = new DatabaseSync(host.databasePath, { readOnly: true });
        try {
          db.exec('PRAGMA busy_timeout=10000');
          for (const table of ['Channel', 'ProgramSchedule', 'Playout']) {
            expect(db.prepare(`SELECT COUNT(*) AS n FROM "${table}"`).get()?.n, table).toBe(0);
          }
          if (configured) {
            expect(db.prepare(`SELECT l."Name", l."MediaKind", COUNT(p."Id") AS paths
              FROM "LocalLibrary" a JOIN "Library" l ON l."Id"=a."Id"
              JOIN "LibraryPath" p ON p."LibraryId"=l."Id" GROUP BY l."Id" ORDER BY l."Id"`).all())
              .toEqual([{ Name: 'Cinema', MediaKind: 1, paths: 2 }, { Name: 'Series', MediaKind: 2, paths: 1 }]);
          }
        } finally {
          db.close();
        }
      };
      try {
        // Even a slow WASM request must leave one complete, stable setup form.
        let release!: () => void;
        const held = new Promise<void>(resolve => { release = resolve; });
        if (javaScriptEnabled) {
          await page.route('**/pkg/*.wasm', async route => {
            await held;
            await route.continue();
          });
        }
        let initial;
        try {
          await page.goto('/', { waitUntil: 'domcontentloaded' });
          await expect(dialog).toBeVisible();
          await expect(dialog.locator('select[name="language"]')).toBeVisible();
          expect(await dialog.evaluate(element => element.matches(':modal'))).toBe(false);
          await expect.poll(() => page.evaluate(() => document.fonts.status)).toBe('loaded');
          initial = await dialog.boundingBox();
        } finally {
          release();
        }
        await ready();
        if (javaScriptEnabled) await page.unroute('**/pkg/*.wasm');
        verifyLineup(false);
        await expectStep('1');
        const language = await setup.locator('select[name="language"]').inputValue();
        if (javaScriptEnabled) {
          const hydrated = await dialog.boundingBox();
          if (!initial || !hydrated) throw new Error('Missing setup dialog geometry');
          for (const key of ['x', 'y', 'width', 'height'] as const) {
            expect(Math.abs(initial[key] - hydrated[key]), key).toBeLessThanOrEqual(1);
          }
          expect(hydrated.width).toBeLessThanOrEqual(1024);
        }
        await capture('01-language');
        if (javaScriptEnabled) {
          await page.keyboard.press('Tab');
          const pause = dialog.locator('button[value="pause"]');
          await expect(pause).toBeFocused();
          // The modal keeps the dashboard out of the active keyboard order.
          await page.evaluate(() => document.getElementById('admin-main')?.focus());
          await expect(pause).toBeFocused();
          await page.mouse.click(5, 5);
          await expect(dialog).toBeVisible();
          expect(await dialog.evaluate(element => element.matches(':modal'))).toBe(true);
          await page.keyboard.press('Escape');
          await expect(resume).toBeFocused();
          await expect(dialog).toHaveCount(0);
          await ready();
          await submit('resume');
          await expectStep('1');
        }
        expect((await page.request.post('/admin-api/onboarding', {
          headers: { Origin: 'https://other.invalid' }, form: { intent: 'pause', revision: '0' },
        })).status()).toBe(403);
        await submit('begin');
        await expectStep('2');
        await capture('02-installation');
        for (const choice of ['import', 'restore']) {
          await submit(choice);
          await expectStep('3');
          await capture('03-' + choice);
          await submit('back');
          await expectStep('2');
        }
        await submit('new');
        await expectStep('3');
        await capture('03-profile');
        // The isolated host owns explicit paths. A form cannot replace them.
        await expect(setup.locator('[name="profile_location"]:visible')).toHaveCount(0);
        await expect(setup.locator('[data-setup-replace]')).toHaveCount(0);
        await submit('profile_use');
        await expectStep('4');
        await expect(setup.locator('#local-library-kind option')).toHaveCount(7);
        await capture('04-new');
        for (const source of ['emby', 'jellyfin', 'plex']) {
          await setup.locator(`a[href^="/media/sources/${source}"]`).click();
          await ready();
          expect(new URL(page.url()).pathname).toMatch(new RegExp('^/media/sources/' + source));
          await page.locator('a[data-setup-return]').click();
          await ready();
          await expectStep('4');
          await expect(setup.locator('#local-library-name')).toBeVisible();
        }
        for (const [name, kind, folders] of [
          ['Cinema', '1', ['Movies', 'Classics']], ['Series', '2', ['Shows']],
        ] as const) {
          const paths = folders.map(folder => join(dirname(host.databasePath), folder));
          for (const path of paths) mkdirSync(path);
          await setup.locator('#local-library-name').fill(name);
          await setup.locator('#local-library-kind').selectOption(kind);
          await setup.locator('#local-library-paths').fill(paths.join('\n'));
          await submit('library');
          await expect(setup).toContainText(name);
        }
        await submit('pause');
        await expect(resume).toBeVisible();
        await expect(dialog).toHaveCount(0);
        await host.restart();
        await page.goto('/');
        await ready();
        await expect(dialog).toHaveCount(0);
        await submit('resume');
        await expectStep('4');
        await expect(setup).toContainText('Cinema');
        await expect(setup).toContainText('Series');
        await capture('04-libraries');
        verifyLineup(true);
        if (javaScriptEnabled) {
          // Exercise the long form at 320 CSS pixels before restoring the desktop viewport.
          await page.setViewportSize({ width: 320, height: 560 });
          await expect(dialog).toBeInViewport({ ratio: 1 });
          const dimensions = await dialog.evaluate(element => ({
            scrollWidth: element.scrollWidth, width: element.clientWidth,
            scrollHeight: element.scrollHeight, height: element.clientHeight,
          }));
          expect(dimensions.scrollWidth).toBeLessThanOrEqual(dimensions.width);
          expect(dimensions.scrollHeight).toBeGreaterThan(dimensions.height);
          const finish = dialog.locator('button[value="finish"]');
          await finish.focus();
          await expect(finish).toBeInViewport({ ratio: 1 });
          expect(await dialog.evaluate(element => element.scrollTop)).toBeGreaterThan(0);
          await page.screenshot({ path: info.outputPath('04-libraries-narrow.png') });
          await page.setViewportSize({ width: 1920, height: 1080 });
        }
        await submit('finish');
        await expect(setup).toHaveCount(0);
        await expect(dialog).toHaveCount(0);
        await page.reload();
        await ready();
        await expect(setup).toHaveCount(0);
        await expect(dialog).toHaveCount(0);
        await submit('open');
        await expectStep('1');
        await expect(setup.locator('select[name="language"]')).toHaveValue(language);
        await submit('pause');
        await expect(dialog).toHaveCount(0);
        verifyLineup(true);
        expect(errors).toEqual([]);
      } finally {
        await context.close();
      }
    });
}
