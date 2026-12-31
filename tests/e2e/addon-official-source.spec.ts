import { expect, type Page } from '@playwright/test';
import { DatabaseSync } from 'node:sqlite';
import { dirname, join } from 'node:path';
import { test } from './isolated-web-host';
import { waitForHydration } from './hydration';

test.use({ offlineHostHttps: true });

async function confirmPackageChange(page: Page) {
  await Promise.all([
    page.waitForEvent('framenavigated', frame => frame === page.mainFrame()),
    page.getByRole('dialog').getByRole('button', { name: 'Confirm', exact: true }).click(),
  ]);
  await page.waitForLoadState('load');
  await waitForHydration(page);
}

test('the add-on manager explains a stale update request in the selected language', async ({ browser, isolatedWebHost }) => {
  const context = await browser.newContext({ baseURL: isolatedWebHost.baseURL });
  try {
    const manager = await context.newPage();
    await manager.request.post('/admin-api/settings/ui/save', {
      form: { language: 'nl', is_dark_mode: 'true' }, maxRedirects: 0,
    });
    await manager.goto('/settings/addons');
    await waitForHydration(manager);
    const check = manager.getByRole('button', { name: 'Controleren op updates', exact: true });
    await expect(check).toBeEnabled({ timeout: 25_000 });

    const other = await context.newPage();
    await other.goto('/settings/addons?view=sources');
    const source = other.getByRole('region', { name: 'Officiële repository' });
    await source.getByRole('button', { name: 'Uitschakelen', exact: true }).click();
    await expect(source.getByRole('button', { name: 'Inschakelen', exact: true })).toBeVisible();

    await check.click();
    await expect(manager.getByText(/De bron is gewijzigd/)).toBeVisible();
    await manager.reload();
    await expect(check).toBeDisabled();
  } finally {
    await context.close();
  }
});

for (const javaScriptEnabled of [true, false]) {
  test(`official source survives restart and respects removal with JavaScript=${javaScriptEnabled}`, async ({ browser, isolatedWebHost }) => {
    test.setTimeout(90_000); // Includes two owned server restarts and the package review.
    const context = await browser.newContext({ baseURL: isolatedWebHost.baseURL, javaScriptEnabled });
    try {
      const page = await context.newPage();
      await page.request.post('/admin-api/settings/ui/save', {
        form: { language: 'en-us', is_dark_mode: 'true' },
      });
      const url = '/settings/addons?view=sources';
      await page.goto(url);
      if (javaScriptEnabled) await waitForHydration(page);
      const source = page.getByRole('region', { name: 'Official repository' });
      const browse = '/settings/addons?view=browse&state=repository%3Aorg.ersatzrs.repository.official';
      const offers = page.getByTestId('available-addon-row');
      const sourceId = 'org.ersatzrs.repository.official';
      const addonId = 'org.ersatzrs.addon.internet-archive';
      const details = `/settings/addons/${addonId}?source=${sourceId}`;
      const storagePath = join(dirname(isolatedWebHost.databasePath), 'archive-media');
      let approvedDigest: string | undefined;
      const installed = () => {
        const db = new DatabaseSync(isolatedWebHost.databasePath, { readOnly: true });
        try {
          return db.prepare('SELECT SourceId, Enabled, ContentSha256 FROM AddonInstallation WHERE AddonId = ?')
            .get(addonId);
        } finally {
          db.close();
        }
      };
      await expect(source.getByRole('button', { name: 'Disable', exact: true })).toBeVisible();
      await expect.poll(() => {
        const db = new DatabaseSync(isolatedWebHost.databasePath, { readOnly: true });
        try {
          return db.prepare('SELECT RefreshError FROM OfficialAddonSource WHERE Id = 1').get()?.RefreshError;
        } finally {
          db.close();
        }
      }, { timeout: 25_000 }).toBe('network');
      await page.reload();
      await expect(source).toContainText('The last check failed. The previous catalog remains available.');
      await expect(source).toContainText('Bundled with ErsatzRS');
      await page.goto(browse);
      await expect(offers).toHaveCount(6);
      if (javaScriptEnabled) {
        expect(installed()).toBeUndefined();
        const db = new DatabaseSync(isolatedWebHost.databasePath, { readOnly: true });
        try {
          const offer = db.prepare('SELECT ContentSha256 FROM AddonSourceOffer WHERE SourceId = ? AND AddonId = ?')
            .get(sourceId, addonId);
          approvedDigest = String(offer?.ContentSha256);
          expect(approvedDigest).toMatch(/^[a-f0-9]{64}$/);
        } finally {
          db.close();
        }
        const packageLink = offers.locator('a[href*="org.ersatzrs.addon.internet-archive?source="]');
        await packageLink.click();
        await waitForHydration(page);
        await page.getByRole('button', { name: 'Install', exact: true }).click();
        await confirmPackageChange(page);
        await expect(page.getByRole('button', { name: 'Enable', exact: true })).toBeVisible();
        expect(installed()).toEqual({ SourceId: sourceId, Enabled: 0, ContentSha256: approvedDigest });
        const setting = page.getByTestId('addon-setting-row').filter({ hasText: 'Media storage location' });
        await setting.getByRole('textbox').fill(storagePath);
        await setting.getByRole('button', { name: 'Save' }).click();
        await expect(setting.getByRole('status')).toContainText('Saved.');
      }
      await page.goto(url);
      const automatic = source.getByRole('switch', { name: 'Automatically update this repository' });
      const manual = source.locator('button[value=check_now]');
      await expect(manual).toHaveAccessibleName('Retry');
      await expect(source).toContainText('Bundled with ErsatzRS');
      await expect(source.getByText('Last check attempted', { exact: true })).toBeVisible();
      await expect(source.getByText('Last successful check', { exact: true })).toBeVisible();
      await expect(automatic).toBeChecked();
      await automatic.uncheck();
      await source.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(automatic).not.toBeChecked();
      await expect(manual).toBeEnabled();
      await manual.click();
      await expect(source.getByRole('status').filter({ hasText: 'Update check requested.' })).toBeVisible();
      await expect(automatic).not.toBeChecked();
      await source.getByRole('button', { name: 'Disable', exact: true }).click();
      await expect(manual).toBeDisabled();
      await expect(source.getByRole('button', { name: 'Enable', exact: true })).toBeVisible();

      await isolatedWebHost.restart();
      await page.goto(browse);
      await expect(offers).toHaveCount(0);
      await page.goto(url);
      await expect(automatic).toBeDisabled();
      await source.getByRole('button', { name: 'Enable', exact: true }).click();
      await expect(automatic).not.toBeChecked();
      await expect(manual).toBeEnabled();
      await automatic.check();
      await source.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(automatic).toBeChecked();
      await source.getByRole('link', { name: 'Remove source', exact: true }).click();
      await source.getByRole('link', { name: 'Cancel', exact: true }).click();
      await expect(source.getByRole('button', { name: 'Disable', exact: true })).toBeVisible();
      await source.getByRole('link', { name: 'Remove source', exact: true }).click();
      await source.getByRole('button', { name: 'Remove source', exact: true }).click();
      const adopt = source.getByRole('button', { name: 'Use official repository' });
      await expect(adopt).toBeVisible();

      await isolatedWebHost.restart();
      await page.goto(url);
      if (javaScriptEnabled) expect(installed()).toEqual({ SourceId: null, Enabled: 0, ContentSha256: approvedDigest });
      await adopt.click();
      await expect(source.getByRole('button', { name: 'Disable', exact: true })).toBeVisible();
      if (javaScriptEnabled) {
        expect(installed()?.SourceId).toBeNull();
        await page.goto(details);
        await waitForHydration(page);
        await page.getByRole('button', { name: 'Use this source', exact: true }).click();
        const dialog = page.getByRole('dialog');
        await expect(dialog).toContainText('Your settings and data are preserved.');
        await confirmPackageChange(page);
        await expect.poll(installed).toEqual({ SourceId: sourceId, Enabled: 0, ContentSha256: approvedDigest });
        await expect(page.getByRole('button', { name: 'Update', exact: true })).toBeDisabled();
        const setting = page.getByTestId('addon-setting-row').filter({ hasText: 'Media storage location' });
        await expect(setting.getByRole('textbox')).toHaveValue(storagePath);
      }
    } finally {
      await context.close();
    }
  });
}
