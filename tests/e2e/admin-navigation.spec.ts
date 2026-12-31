import { expect, test, type Locator, type Page } from '@playwright/test';
import { DatabaseSync } from 'node:sqlite';
import { waitForHydration } from './hydration';
import { test as isolatedTest } from './isolated-web-host';

async function checkHeader(page: Page) {
  const header = page.getByRole('banner');
  await expect(header.getByRole('link', { name: 'ErsatzRS' })).toHaveAttribute('href', '/');
  await expect(header.getByRole('searchbox')).toBeInViewport();
  for (const href of ['/iptv/channels.m3u', '/iptv/xmltv.xml']) {
    await expect(header.locator(`a[href="${href}"]`)).toBeInViewport();
  }
  expect(await header.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
}

for (const dark of [true, false]) {
  isolatedTest(`active drawer links and collapsed groups use the same tint without a left stripe (${dark ? 'dark' : 'light'})`, async ({
    browser, isolatedWebHost,
  }) => {
    // Each of the 14 routes loads and hydrates a fresh document. Keep the
    // individual visibility, hydration and style assertion timeouts unchanged.
    isolatedTest.setTimeout(60_000);
    const page = await browser.newPage({ baseURL: isolatedWebHost.baseURL, viewport: { width: 1280, height: 840 } });
    const drawer = page.locator('[data-nav-drawer]');
    try {
      await page.request.post('/admin-api/settings/ui/save', {
        form: { language: 'nl', is_dark_mode: String(dark) }, maxRedirects: 0,
      });
      const checkActive = async (item: Locator) => {
        await expect(item).toHaveCSS('box-shadow', 'none');
        await expect(item).toHaveCSS('border-left-width', '0px');
        await expect(item).toHaveCSS('background-color', dark ? 'rgb(27, 51, 32)' : 'rgb(220, 245, 223)');
        await expect(item).toHaveCSS('color', dark ? 'rgb(98, 223, 125)' : 'rgb(0, 107, 44)');
      };
      for (const path of ['/channels', '/epg', '/ffmpeg', '/ffmpeg/profiles', '/ffmpeg/add',
        '/watermarks', '/watermarks/add', '/graphics-elements', '/graphics-elements/add',
        '/teletext-elements', '/teletext-elements/add', '/element-groups', '/media/sources/local', '/media/sources/local/add',
        '/media/sources/jellyfin', '/media/libraries']) {
        await page.goto(path);
        await waitForHydration(page);
        const link = drawer.locator('a[aria-current="page"]');
        await expect(link).toHaveAttribute('href', path.replace(/\/(add|profiles)$/, ''));
        const group = drawer.locator('details').filter({ has: page.locator('a[aria-current="page"]') });
        if (await group.count()) {
          const summary = group.locator('summary');
          if (await link.isVisible()) await summary.press('Enter');
          await checkActive(summary);
          await summary.press('Enter');
        }
        await checkActive(link);
      }
    } finally {
      await page.close();
    }
  });
}

for (const mode of ['keyboard', 'pointer'] as const) {
  test(`Channels reaches Jellyfin and Settings by ${mode}`, async ({ page }) => {
    const mobile = mode === 'pointer';
    await page.setViewportSize({ width: mobile ? 320 : 1280, height: 800 });
    const activate = (control: Locator) => mobile ? control.click() : control.press('Enter');
    const drawer = page.locator('[data-nav-drawer]');
    const sources = drawer.locator('[data-nav-group="media-sources"]');
    for (const path of ['/media/sources/jellyfin', '/settings/ffmpeg']) {
      await page.goto('/channels');
      await waitForHydration(page);
      if (mobile) await activate(page.locator('[data-nav-drawer-toggle]'));
      await expect(drawer.locator('a[aria-current="page"]')).toHaveAttribute('href', '/channels');
      if (path === '/media/sources/jellyfin' && !await sources.evaluate(el => el.hasAttribute('open'))) {
        await activate(sources.locator('summary'));
      }
      const link = drawer.locator(`a[href="${path}"]`);
      await expect(link).toBeVisible();
      await activate(link);
      await expect(page).toHaveURL(path);
      await waitForHydration(page);
      await expect(page.locator('[data-not-found]')).toHaveCount(0);
      await expect(drawer.locator('a[aria-current="page"]')).toHaveAttribute('href', path);
      await expect(sources).toHaveJSProperty('open', true);
    }
  });
}

test('skip link, Escape and desktop drawer preferences survive responsive layout changes', async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 800 });
  await page.goto('/channels');
  await waitForHydration(page);
  await page.keyboard.press('Tab');
  await expect(page.locator('a[href="#admin-main"]')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('#admin-main')).toBeFocused();

  const toggle = page.locator('[data-nav-drawer-toggle]');
  const drawer = page.locator('[data-nav-drawer]');
  await expect(drawer).toHaveCount(1);
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await checkHeader(page);
  await toggle.click();
  await page.reload();
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  for (const width of [1023, 768, 767, 320]) {
    await page.setViewportSize({ width, height: 800 });
    await checkHeader(page);
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await expect(drawer).not.toBeInViewport({ ratio: 0.01 });
  }

  await toggle.press('Enter');
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await expect(drawer.locator(':focus')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(toggle).toBeFocused();
  await expect(drawer).toHaveAttribute('inert', '');
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');

  // An open mobile overlay must not overwrite the saved desktop choice.
  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await page.setViewportSize({ width: 1024, height: 800 });
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await toggle.click();
  await page.setViewportSize({ width: 1023, height: 800 });
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await page.setViewportSize({ width: 1024, height: 800 });
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await expect(drawer).toBeInViewport();
});

test('the drawer remains operable at double zoom with storage blocked', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 900 });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.addInitScript(() => {
    Storage.prototype.getItem = () => { throw new DOMException('Storage blocked', 'SecurityError'); };
    Storage.prototype.setItem = () => { throw new DOMException('Storage blocked', 'SecurityError'); };
  });
  await page.goto('/channels');
  await page.evaluate(() => { document.body.style.zoom = '2'; });
  await checkHeader(page);
  const toggle = page.locator('#nav-toggle');
  await toggle.click();
  await expect(page.locator('[data-nav-drawer] a[href="/channels"]')).toBeInViewport();
  await page.keyboard.press('Escape');
  await expect(toggle).toBeFocused();
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
});

test.describe('server-rendered navigation', () => {
  test.use({ javaScriptEnabled: false, viewport: { width: 320, height: 800 } });

  test('navigation, IPTV downloads and global search work on a narrow screen without scripts', async ({ page }) => {
    await page.goto('/channels');
    await checkHeader(page);
    const drawer = page.locator('[data-nav-drawer]');
    const jellyfin = drawer.locator('a[href="/media/sources/jellyfin"]');
    if (!await jellyfin.isVisible()) await drawer.locator('[data-nav-group="media-sources"] summary').click();
    await jellyfin.click();
    await expect(page).toHaveURL('/media/sources/jellyfin');
    await drawer.locator('a[href="/settings/ffmpeg"]').click();
    await expect(page).toHaveURL('/settings/ffmpeg');

    const header = page.getByRole('banner');
    for (const [path, content] of [['/iptv/channels.m3u', /^#EXTM3U/], ['/iptv/xmltv.xml', /<tv\b/]] as const) {
      const link = header.locator(`a[href="${path}"]`);
      await expect(link).toHaveAttribute('target', '_blank');
      const response = await page.request.get(path);
      expect(response.status()).toBe(200);
      expect(await response.text()).toMatch(content);
    }

    const query = 'title:"A & B"';
    const search = header.getByRole('searchbox');
    await search.fill(query);
    await search.press('Enter');
    await expect(page).toHaveURL(url => url.pathname === '/search' && url.searchParams.get('query') === query);
  });
});

isolatedTest('drawer distinguishes quiet, warning and unreadable counts on the server', async ({
  browser, isolatedWebHost: host,
}) => {
  const db = new DatabaseSync(host.databasePath);
  const page = await browser.newPage({ baseURL: host.baseURL, javaScriptEnabled: false });
  try {
    db.exec('PRAGMA busy_timeout = 10000');
    const snapshot = db.prepare('INSERT OR REPLACE INTO ConfigElement ("Key", "Value") VALUES (?, ?)');
    snapshot.run('health.results', '[]');
    await page.goto('/channels');
    const health = page.locator('[data-health-badges]');
    const errors = health.locator('[data-health-error-badge]');
    const warnings = health.locator('[data-health-warning-badge]');
    const playout = page.locator('[data-playout-warning-badge]');
    await expect(health).toHaveAttribute('data-state', 'ready');
    await expect(playout).toHaveAttribute('hidden', '');
    // Startup and FFmpeg can independently contribute health issues.
    const initialErrors = Number(await errors.textContent());
    const initialWarnings = Number(await warnings.textContent());
    const issue = (status: string) => ({
      title: 'Navigation ' + status, status, message: 'Test issue', brief_message: 'Test issue',
    });
    snapshot.run('health.results', JSON.stringify([issue('Warning')]));
    db.exec(`
      INSERT INTO Channel (Id, Number, Name, FFmpegProfileId, IdleBehavior, MusicVideoCreditsMode,
        PlayoutMode, PlayoutSource, SongVideoMode, SortNumber, StreamSelectorMode, StreamingMode,
        SubtitleMode, TranscodeMode, UniqueId)
      VALUES (101, '101', 'Navigation', (SELECT MIN(Id) FROM FFmpegProfile), 0,0,0,0,0,101,0,0,3,0,'101');
      INSERT INTO Playout (Id, ChannelId, ScheduleKind, Seed) VALUES (101,101,0,0);
      INSERT INTO PlayoutBuildStatus (PlayoutId, LastBuild, Success, Message)
        VALUES (101, datetime('now', '+1 hour'), 0, 'Test warning');
    `);
    await page.reload();
    await expect(playout).toBeVisible();
    await expect(playout).toHaveText('1');
    await expect(warnings).toHaveText(String(initialWarnings + 1));
    if (!initialErrors) await expect(warnings).toBeVisible();
    snapshot.run('health.results', JSON.stringify([issue('Warning'), issue('Fail')]));
    await page.reload();
    await expect(errors).toHaveText(String(initialErrors + 1));
    await expect(warnings).toBeHidden();
    snapshot.run('health.results', '{');
    await page.reload();
    await expect(health).toHaveAttribute('data-state', 'error');
    await expect(errors).toBeVisible();
    await expect(errors).toHaveText('?');
    await expect(health).toHaveAttribute('title', 'Not available');
  } finally {
    db.close();
    await page.close();
  }
});
