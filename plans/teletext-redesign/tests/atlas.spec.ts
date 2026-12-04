import { expect, type Page, test } from '@playwright/test';
import { join } from 'node:path';

const atlas = 'http://atlas.test/atlas.html';

test.beforeEach(async ({ context }) => {
  await context.route('http://atlas.test/**', async route => {
    const path = new URL(route.request().url()).pathname;
    if (!/^\/(atlas\.(html|css|js)|style\.css|assets\/[\w.-]+)$/.test(path)) {
      return route.fulfill({ status: 404 });
    }
    await route.fulfill({ path: join(__dirname, '..', path) });
  });
});

test('an unreadable publication stays unavailable while the draft remains editable', async ({ page }) => {
  await page.goto(atlas + '#g310');
  await expect(page.locator('#edition-label')).toHaveText('Published G07');
  await page.locator('#working-pages').click();
  await page.getByRole('button', { name: 'Teletext opslaan' }).click();
  await expect(page.locator('#edition-label')).toHaveText('Published G08');
  await page.locator('#published-pages').click();

  await page.evaluate(() => sessionStorage.setItem('deny-channel-storage', 'true'));
  await page.addInitScript(() => {
    if (sessionStorage.getItem('deny-channel-storage')) {
      Object.defineProperty(window, 'indexedDB', { get() { throw new DOMException('Denied', 'SecurityError'); } });
    }
  });
  await page.reload();
  await expect(page.locator('#empty-reader')).toContainText('Published edition unavailable');
  await expect(page.locator('#teletext-preview')).toBeHidden();
  await expect(page.locator('.page-row:visible')).toHaveCount(0);
  await page.locator('#working-pages').click();
  await expect(page.getByRole('button', { name: 'Teletext opslaan' })).toBeDisabled();
  await page.getByRole('button', { name: 'Edit page 310', exact: true }).click();
  await page.getByLabel('Page title', { exact: true }).fill('Edited offline');
  await page.locator('#apply-operation').click();
  await expect(page.locator('.row-title').filter({ hasText: 'Edited offline' })).toBeVisible();
  await expect(page.locator('#save-status')).toContainText('editie niet beschikbaar');
  await page.locator('#published-pages').click();
  await page.evaluate(() => sessionStorage.removeItem('deny-channel-storage'));
  await page.reload();
  await expect(page.locator('#edition-label')).toHaveText('Published G08');
  await expect(page.locator('.row-title').filter({ hasText: 'Station notes' })).toBeVisible();
});

test('inspecting the published edition cannot publish a hidden draft edit', async ({ page }) => {
  await page.goto(atlas + '#p310');
  await page.getByRole('button', { name: 'Edit page 310', exact: true }).click();
  await page.getByLabel('Page title', { exact: true }).fill('Replacement title');
  await page.locator('#apply-operation').click();
  await page.locator('#published-pages').click();
  await page.locator('.page-row > a[href="#g310"]').click();
  await expect(page.locator('#p310 h2')).toHaveText('Station notes');
  await expect(page.locator('#channel-settings button')).toBeHidden();
  await page.locator('#channel-settings').evaluate((form: HTMLFormElement) => form.requestSubmit());
  await expect(page.locator('#edition-label')).toHaveText('Published G07');
  await page.locator('#working-pages').click();
  await expect(page.locator('.row-title').filter({ hasText: 'Replacement title' })).toBeVisible();
  await page.getByRole('button', { name: 'Teletext opslaan' }).click();
  await expect(page.locator('#edition-label')).toHaveText('Published G08');
});

test('undoing an added subpage preserves the published generation', async ({ page }) => {
  await page.goto(atlas + '#p310');
  const save = page.getByRole('button', { name: 'Teletext opslaan' });
  await save.click();
  await expect(page.locator('#edition-label')).toHaveText('Published G08');
  await page.getByRole('button', { name: 'Add subpage to 310' }).click();
  await page.locator('#apply-subpage').click();
  await page.getByRole('button', { name: 'Remove subpage 310 · 2/2' }).click();
  await page.locator('#apply-operation').click();
  await save.click();
  await expect(page.locator('#save-status')).toHaveText('Deze editie is al gepubliceerd.');
  await page.reload();
  await expect(page.locator('#edition-label')).toHaveText('Published G08');
});

test('the progress line and pause button stay in place across mobile subpages', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto(atlas + '#p201');
  const control = page.locator('#cycle-preview');
  const progress = page.locator('#cycle-progress');
  await control.scrollIntoViewIfNeeded();
  await page.evaluate(() => document.fonts.ready);
  await page.clock.install();
  await control.click();
  const buttonBox = await control.boundingBox();
  const progressBox = await progress.boundingBox();
  for (const part of ['2/2', '1/2']) {
    await page.clock.fastForward(10_100);
    await expect(page.locator('#subcode')).toHaveText('Page 201 · ' + part);
    expect(await control.boundingBox()).toEqual(buttonBox);
    expect(await progress.boundingBox()).toEqual(progressBox);
  }
  await control.click();
  await expect(control.locator('.play-label')).toBeVisible();
});

async function renameStation(page: Page, title: string) {
  await page.getByRole('button', { name: 'Edit page 310', exact: true }).click();
  await page.getByLabel('Page title', { exact: true }).fill(title);
  await page.locator('#apply-operation').click();
}

test('the inspector reads the latest publication without rebasing a stale working draft', async ({ context, page }) => {
  await page.goto(atlas);
  const publisher = await context.newPage();
  await publisher.goto(atlas);
  await renameStation(page, 'My unsaved title');
  await renameStation(publisher, 'Published in the other tab');
  await publisher.getByRole('button', { name: 'Teletext opslaan' }).click();
  await expect(publisher.locator('#edition-label')).toHaveText('Published G08');

  await page.locator('#published-pages').click();
  await expect(page.locator('#edition-label')).toHaveText('Published G08');
  await page.locator('.page-row > a[href="#g310"]').click();
  await expect(page.locator('#p310 h2')).toHaveText('Published in the other tab');
  await page.locator('#working-pages').click();
  await expect(page.getByRole('link', { name: 'My unsaved title', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Teletext opslaan' }).click();
  await expect(page.locator('#save-status')).toContainText('ander tabblad');
});

async function editGuideSource(page: Page, part: number, source: string) {
  await page.getByRole('button', { name: 'Edit subpage 201 · ' + part + '/2' }).click();
  await page.locator('#subpage-source').selectOption(source);
  await page.locator('#apply-subpage').click();
}

test('restoring built-in source overrides in a different insertion order preserves the generation', async ({ page }) => {
  await page.goto(atlas + '#p201-2');
  await editGuideSource(page, 1, '02');
  await editGuideSource(page, 2, '03');
  const save = page.getByRole('button', { name: 'Teletext opslaan' });
  await save.click();
  await expect(page.locator('#edition-label')).toHaveText('Published G08');
  await editGuideSource(page, 1, '');
  await editGuideSource(page, 1, '02');
  await save.click();
  await expect(page.locator('#save-status')).toHaveText('Deze editie is al gepubliceerd.');
  await expect(page.locator('#edition-label')).toHaveText('Published G08');
});

test('changing the playback order of added subpages advances the generation', async ({ page }) => {
  await page.goto(atlas + '#p310');
  const add = async (title: string) => {
    await page.getByRole('button', { name: 'Add subpage to 310' }).click();
    await page.locator('#subpage-title').fill(title);
    await page.locator('#apply-subpage').click();
  };
  await add('First addition');
  await add('Second addition');
  const save = page.getByRole('button', { name: 'Teletext opslaan' });
  await save.click();
  await expect(page.locator('#edition-label')).toHaveText('Published G08');
  await page.getByRole('button', { name: 'Remove subpage 310 · 2/3' }).click();
  await page.locator('#apply-operation').click();
  await add('First addition');
  await save.click();
  await expect(page.locator('#edition-label')).toHaveText('Published G09');
  await page.goto(atlas + '#g310-2');
  await expect(page.locator('#p310 h2')).toHaveText('Second addition');
});

test('a malformed legacy edition can be corrected and imported on reload', async ({ page }) => {
  const storageKey = 'ersatzrs.design.page-atlas.northline.pages.v2';
  await page.goto(atlas);
  await expect(page.locator('#edition-label')).toHaveText('Draft R08');
  const legacy = { revision: 12, selectedRevision: 12, generation: 10,
    pages: { 310: 'Legacy station' }, selectedPages: { 310: 'Legacy station' } };
  for (const invalid of ['{', JSON.stringify({ ...legacy, pages: { 310: '' } })]) {
    await page.evaluate(([key, value]) => localStorage.setItem(key, value), [storageKey, invalid]);
    await page.reload();
    await expect(page.locator('#save-status')).toContainText('editie niet beschikbaar');
  }
  await page.evaluate(([key, value]) => localStorage.setItem(key, value), [storageKey, JSON.stringify(legacy)]);
  await page.goto(atlas + '?read=legacy#g310');
  await expect(page.locator('#edition-label')).toHaveText('Published G10');
  await expect(page.locator('#p310 h2')).toHaveText('Legacy station');
  await page.evaluate(key => localStorage.removeItem(key), storageKey);
  await page.reload();
  await expect(page.locator('#edition-label')).toHaveText('Published G10');
});

test('an untitled guide subpage uses its effective programme range', async ({ page }) => {
  await page.goto(atlas + '#p201-2');
  await page.getByRole('button', { name: 'Edit subpage 201 · 2/2' }).click();
  await page.locator('#subpage-range').selectOption('early');
  await expect(page.locator('#subpage-title')).toHaveAttribute('placeholder', 'Early evening');
  await page.locator('#apply-subpage').click();
  await expect(page.locator('.sheet:visible h2')).toHaveText('Early evening · Northline');
  await expect(page.locator('.sheet:visible .tx-time').first()).toContainText('18:00');
  await expect(page.locator('#subcode')).toHaveText('Page 201 · 2/2');
});
