import { expect } from '@playwright/test';
import { DatabaseSync } from 'node:sqlite';
import { waitForHydration } from './hydration';
import { test } from './isolated-web-host';

function seedAddons(path: string) {
  const db = new DatabaseSync(path);
  try {
    db.exec('PRAGMA busy_timeout = 10000');
    const insert = db.prepare(`INSERT INTO AddonInstallation (
      AddonId, TrustTier, Version, Enabled, PackageSha256, ContentSha256,
      ManifestJson, InstallPath, DataNamespace, InstalledAt, UpdatedAt
    ) VALUES (?, 'sideloaded', '1.0.0', ?, ?, ?, ?, ?, ?, ?, ?)`);
    const stamp = '2026-09-10T00:00:00Z';
    for (const [slug, enabled] of [['one', 1], ['two', 0]] as const) {
      const id = 'org.example.filters.' + slug;
      const manifest = {
        manifest_version: 1, id, version: '1.0.0', license: 'MIT', host_version: '*',
        source_url: 'https://example.test/filters', name: { 'en-US': 'Écran ' + slug },
        summary: { 'en-US': 'An installed package with a long identifier.' },
        capabilities: [{ id: 'addon.check.v1' }],
        entrypoints: { any: { path: 'example.sh', kind: 'posix_shell' } },
        permissions: { network_hosts: [], media_read: false, managed_ffmpeg: false, external_commands: [] },
        settings: [], panels: [],
      };
      insert.run(id, enabled, '0'.repeat(64), '1'.repeat(64), JSON.stringify(manifest), id, slug, stamp, stamp);
    }
  } finally {
    db.close();
  }
}

for (const javaScriptEnabled of [true, false]) {
  test(`add-on search and status survive reload without changing package state (JS ${javaScriptEnabled})`, async ({
    browser, isolatedWebHost: host,
  }) => {
    seedAddons(host.databasePath);
    const page = await browser.newPage({
      baseURL: host.baseURL, javaScriptEnabled, viewport: { width: 320, height: 840 },
    });
    try {
      await page.request.post('/admin-api/settings/ui/save', {
        form: { language: 'en-us', is_dark_mode: 'false' }, maxRedirects: 0,
      });
      await page.goto('/settings/addons');
      if (javaScriptEnabled) await waitForHydration(page);
      const manager = page.getByTestId('addons-settings-page');
      const search = manager.getByRole('searchbox', { name: 'Search add-ons', exact: true });
      const status = manager.getByRole('combobox', { name: 'Status', exact: true });
      const rows = manager.getByTestId('installed-addon-row');
      await expect(rows).toHaveCount(2);
      await expect(page.locator('[data-settings-route-tabs] a')).toHaveCount(8);
      const active = page.locator('[data-nav-drawer] a[aria-current="page"]');
      await expect(active).toHaveAttribute('href', '/settings/ffmpeg');
      await expect(active).toHaveCSS('box-shadow', 'none');
      await expect(active).toHaveCSS('border-left-width', '0px');
      await expect(active).toHaveCSS('background-color', 'rgb(220, 245, 223)');
      await expect(active).toHaveCSS('color', 'rgb(0, 107, 44)');
      await expect(search).toHaveAccessibleName(/add-ons/i);
      await search.fill('écran');
      await status.selectOption('disabled');
      await manager.getByRole('button', { name: 'Search', exact: true }).click();
      await expect(page).toHaveURL(/state=disabled/);
      await page.reload();
      if (javaScriptEnabled) await waitForHydration(page);
      await expect(search).toHaveValue('écran');
      await expect(status).toHaveValue('disabled');
      await expect(rows).toHaveCount(1);
      await expect(rows).toContainText('Écran two');
      await expect(rows).toContainText('Disabled');
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
      await rows.getByRole('link', { name: 'Settings' }).click();
      await expect(page).toHaveURL(/\/settings\/addons\/org\.example\.filters\.two$/);
      await expect(page.locator('[data-settings-route-tabs] a[aria-current="page"]')).toHaveAttribute('href', '/settings/addons');
      await page.goBack();
      await expect(status).toHaveValue('disabled');
      await search.fill('org.example.filters.one');
      await search.press('Enter');
      await expect(manager.getByText('No add-ons match these filters.', { exact: true }).filter({ visible: true })).toBeVisible();
      await status.selectOption('enabled');
      await search.press('Enter');
      await expect(rows).toHaveCount(1);
      await expect(rows).toContainText('Écran one');
      await expect(rows).toContainText('Enabled');
    } finally {
      await page.close();
    }
  });
}
