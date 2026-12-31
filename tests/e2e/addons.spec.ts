import { allowUnknownAddonSources, confirmAddonFile, reviewAddonFile } from './helpers/addon-sources';
import { waitForHydration } from './hydration';
import { expect, test, type Page } from '@playwright/test';
import { DatabaseSync } from 'node:sqlite';
import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';

const DATABASE_PATH = process.env.E2E_DB_PATH ?? process.env.ERSATZRS_DB_PATH;
const APP_STATE_DIR = process.env.E2E_APP_STATE_DIR;
const FIXTURE_ADDON_ID = 'org.example.addon.fixture';
const FIXTURE_REPOSITORY_ID = 'org.example.addons';
const BUNDLE_REPOSITORY_ID = 'org.example.addons.bundle';

test.skip(!DATABASE_PATH, 'E2E_DB_PATH or ERSATZRS_DB_PATH is required.');
test.describe.configure({ mode: 'serial' });

const manifest = {
  manifest_version: 1,
  id: FIXTURE_ADDON_ID,
  version: '1.0.0',
  name: { 'en-US': 'Fixture add-on', nl: 'Test-add-on' },
  summary: { 'en-US': 'Exercises host-rendered add-on settings.' },
  license: 'MIT',
  source_url: 'https://example.test/addon-source',
  host_version: '*',
  capabilities: [
    { id: 'addon.check.v1' },
    { id: 'declarative-panel.v1' },
  ],
  entrypoints: {
    any: { path: 'addon.sh', kind: 'posix_shell' },
  },
  permissions: {
    network_hosts: ['example.test'],
    media_read: false,
    managed_ffmpeg: false,
    external_commands: [],
  },
  settings: [
    {
      key: 'DISPLAY_LABEL',
      label: { 'en-US': 'Display label' },
      kind: 'string',
      required: true,
      default: 'Default value',
      options: [],
    },
    {
      key: 'API_TOKEN',
      label: { 'en-US': 'API token reference' },
      kind: 'secret_reference',
      required: false,
      default: null,
      options: [],
    },
  ],
  panels: [
    {
      id: 'about',
      title: { 'en-US': 'About this add-on' },
      blocks: [
        { kind: 'text', text: { 'en-US': 'Rendered by the ErsatzRS host.' } },
      ],
    },
  ],
};

function fixturePackage(addonId: string): Record<string, string> {
  const manifest = `manifest_version = 1
id = "${addonId}"
version = "1.0.0"
license = "MIT"
source_url = "https://example.invalid/source"
host_version = "*"
[name]
"en-US" = "Dogfood fixture"
[summary]
"en-US" = "Synthetic installation regression"
[[capabilities]]
id = "addon.check.v1"
[entrypoints.any]
path = "addon.sh"
kind = "posix_shell"
[entrypoints.win-x64]
path = "addon.cmd"
kind = "windows_batch"
[permissions]
network_hosts = ["example.invalid"]
media_read = false
managed_ffmpeg = false
external_commands = []
`;
  return {
    'addon.toml': manifest,
    'addon.sh': `#!/bin/sh\nprintf '%s\\n' '{"status":"ready","code":"ready","message":"Fixture ready"}'\n`,
    'addon.cmd': `@echo off\r\necho {"status":"ready","code":"ready","message":"Fixture ready"}\r\n`,
  };
}

function fixtureRepository(addonId: string, repoId: string): Record<string, string> {
  return {
    'repository.toml': `schema_version = 1\nid = "${repoId}"\nname = "Dogfood repository"\n`,
    ...Object.fromEntries(Object.entries(fixturePackage(addonId))
      .map(([name, text]) => [`addons/${addonId}/${name}`, text])),
  };
}

function writeFixtureZip(zip: string, files: Record<string, string>) {
  execFileSync(process.platform === 'win32' ? 'python' : 'python3', ['-c',
      'import json,sys,zipfile; z=zipfile.ZipFile(sys.argv[1],"w"); [z.writestr(k,v) for k,v in json.load(sys.stdin).items()]; z.close()', zip],
      { input: JSON.stringify(files) });
}

function openDatabase(): DatabaseSync {
  const database = new DatabaseSync(DATABASE_PATH!);
  database.exec('PRAGMA busy_timeout=5000');
  return database;
}

function resetFixtures(): void {
  const database = openDatabase();
  try {
    database
      .prepare('DELETE FROM "AddonInstallation" WHERE "AddonId" = ?')
      .run(FIXTURE_ADDON_ID);
    database.prepare('DELETE FROM "AddonSourceOffer" WHERE "SourceId" = ?').run(FIXTURE_REPOSITORY_ID);
    database.prepare('DELETE FROM "AddonSourceOffer" WHERE "SourceId" = ?').run(BUNDLE_REPOSITORY_ID);
    database.prepare('DELETE FROM "AddonSource" WHERE "Id" = ?').run(FIXTURE_REPOSITORY_ID);
    database.prepare('DELETE FROM "AddonSource" WHERE "Id" = ?').run(BUNDLE_REPOSITORY_ID);
    database
      .prepare('DELETE FROM "ConfigElement" WHERE "Key" = ?')
      .run('addons.allow_unverified_sources');
    database
      .prepare('DELETE FROM "ConfigElement" WHERE "Key" IN (?, ?)')
      .run('addons.detail_wait.minimum_seconds', 'addons.detail_wait.maximum_seconds');
  } finally {
    database.close();
  }
  if (APP_STATE_DIR) {
    rmSync(join(APP_STATE_DIR, 'addons', 'repository-bundles', BUNDLE_REPOSITORY_ID), {
      recursive: true,
      force: true,
    });
  }
}

function seedLocalRepository(): void {
  const database = openDatabase();
  try {
    database
      .prepare(`
        INSERT INTO "AddonSource" (
          "Id", "Name", "Kind", "RootPath", "ManifestJson", "ContentSha256",
          "LastScan", "LastError", "StateRevision"
        ) VALUES (?, 'Example add-ons', 'checkout', 'e2e-addon-repository', ?, ?, ?, NULL, 1)
      `)
      .run(
        FIXTURE_REPOSITORY_ID,
        JSON.stringify({
          schema_version: 1,
          id: FIXTURE_REPOSITORY_ID,
          name: 'Example add-ons',
          description: { 'en-US': 'Local repository fixture' },
        }),
        '2'.repeat(64),
        '2026-08-28T10:00:00Z',
      );
  } finally {
    database.close();
  }
}

function seedBundleRepository(): string {
  if (!APP_STATE_DIR) {
    throw new Error('E2E_APP_STATE_DIR is required for repository-bundle removal tests');
  }
  const sourceRoot = join(
    APP_STATE_DIR,
    'addons',
    'repository-bundles',
    BUNDLE_REPOSITORY_ID,
    '0123456789abcdef',
  );
  mkdirSync(sourceRoot, { recursive: true });
  writeFileSync(join(sourceRoot, 'repository.toml'), 'schema_version = 1\n');

  const database = openDatabase();
  try {
    database
      .prepare(`
        INSERT INTO "AddonSource" (
          "Id", "Name", "Kind", "RootPath", "ManifestJson", "ContentSha256",
          "LastScan", "LastError", "StateRevision"
        ) VALUES (?, 'Uploaded fixture repository', 'bundle', ?, ?, ?, ?, NULL, 1)
      `)
      .run(
        BUNDLE_REPOSITORY_ID,
        sourceRoot,
        JSON.stringify({
          schema_version: 1,
          id: BUNDLE_REPOSITORY_ID,
          name: 'Uploaded fixture repository',
        }),
        '3'.repeat(64),
        '2026-08-31T10:00:00Z',
      );
    database
      .prepare(`
        INSERT INTO "AddonSourceOffer" (
          "SourceId", "AddonId", "Version", "ManifestJson", "RelativePath", "ContentSha256"
        ) VALUES (?, ?, '1.0.0', ?, 'addons/org.example.addon.fixture', ?)
      `)
      .run(BUNDLE_REPOSITORY_ID, FIXTURE_ADDON_ID, JSON.stringify(manifest), '4'.repeat(64));
    database
      .prepare('UPDATE "AddonInstallation" SET "SourceId" = ? WHERE "AddonId" = ?')
      .run(BUNDLE_REPOSITORY_ID, FIXTURE_ADDON_ID);
  } finally {
    database.close();
  }
  return sourceRoot;
}

function seedInstalledAddon(): void {
  const database = openDatabase();
  try {
    database
      .prepare(`
        INSERT INTO "AddonInstallation" (
          "AddonId", "RepositoryId", "TrustTier", "Version", "Enabled", "PackageSha256",
          "ContentSha256", "ManifestJson", "InstallPath", "DataNamespace", "InstalledAt", "UpdatedAt"
        ) VALUES (?, NULL, 'sideloaded', ?, 0, ?, ?, ?, ?, 'sideload', ?, ?)
      `)
      .run(
        FIXTURE_ADDON_ID,
        '1.0.0',
        '0'.repeat(64),
        '1'.repeat(64),
        JSON.stringify(manifest),
        '/tmp/ersatzrs-addon-fixture',
        '2026-08-11T00:00:00Z',
        '2026-08-11T00:00:00Z',
      );
  } finally {
    database.close();
  }
}

test.beforeEach(async ({ request }) => {
  resetFixtures();
  seedInstalledAddon();
  seedLocalRepository();
  await request.post('/admin-api/settings/ui/save', {
    form: { is_dark_mode: 'true', language: 'en-us' },
    maxRedirects: 0,
  });
});

test.afterEach(() => resetFixtures());

test('validates and round-trips the global item-detail pacing range', async ({ page }) => {
  await page.goto('/settings/addons');
  await waitForHydration(page);

  await page.getByTestId('addon-defaults').locator('summary').click();
  const settings = page.getByTestId('addon-detail-wait-settings');
  const minimum = settings.getByTestId('addon-detail-wait-minimum');
  const maximum = settings.getByTestId('addon-detail-wait-maximum');
  await expect(minimum).toHaveValue('2');
  await expect(maximum).toHaveValue('16');
  await expect(settings).toContainText('same provider host');

  await minimum.fill('12');
  await maximum.fill('11');
  await settings.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(
    page.locator('[data-toast-severity="error"]').filter({
      hasText: 'minimum does not exceed the maximum',
    }),
  ).toBeVisible();

  await minimum.fill('7');
  await maximum.fill('11');
  await settings.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(
    page.locator('[data-toast-severity="success"]').filter({ hasText: 'Saved.' }),
  ).toBeVisible();
  await expect
    .poll(() => {
      const database = openDatabase();
      try {
        return database
          .prepare(`
            SELECT "Key", "Value" FROM "ConfigElement"
            WHERE "Key" IN (?, ?) ORDER BY "Key"
          `)
          .all(
            'addons.detail_wait.minimum_seconds',
            'addons.detail_wait.maximum_seconds',
          ) as Array<{ Key: string; Value: string }>;
      } finally {
        database.close();
      }
    })
    .toEqual([
      { Key: 'addons.detail_wait.maximum_seconds', Value: '11' },
      { Key: 'addons.detail_wait.minimum_seconds', Value: '7' },
    ]);

  await page.reload();
  await waitForHydration(page);
  await page.getByTestId('addon-defaults').locator('summary').click();
  await expect(page.getByTestId('addon-detail-wait-minimum')).toHaveValue('7');
  await expect(page.getByTestId('addon-detail-wait-maximum')).toHaveValue('11');
});

test('leads with the official catalog and offers one ZIP picker and a labelled checkout folder', async ({ page }) => {
  await page.goto('/settings/addons?view=sources');
  await waitForHydration(page);
  await expect(page.locator('#official-source').getByRole('link', { name: 'Browse add-ons' })).toBeVisible();
  const file = page.locator('#install-from-file input[type=file]');
  await expect(file).toHaveCount(1);
  await expect(file).toBeDisabled();
  const advanced = page.locator('details#addon-source-advanced');
  await expect(advanced).not.toHaveAttribute('open', '');
  await advanced.locator('summary').focus();
  await page.keyboard.press('Enter');
  await expect(advanced.locator('form[action$="/rescan"]')).toBeVisible();
  const row = page.getByTestId('addon-repository-row').filter({ hasText: 'Example add-ons' });
  await expect(row).toContainText(FIXTURE_REPOSITORY_ID);
  await expect(row).toContainText('Git checkout');
});

test('removes an uploaded repository bundle while preserving its installed add-on', async ({ page }) => {
  test.skip(!APP_STATE_DIR, 'E2E_APP_STATE_DIR is required.');
  const sourceRoot = seedBundleRepository();

  await page.goto('/settings/addons?view=sources');
  await waitForHydration(page);
  const row = page
    .getByTestId('addon-repository-row')
    .filter({ hasText: 'Uploaded fixture repository' });
  await row.getByTestId('remove-addon-repository').click();
  const decision = page.locator('#addon-remove-decision');
  await expect(decision).toContainText('Uploaded fixture repository');
  await decision.getByRole('link', { name: 'Cancel' }).click();
  await expect(row).toBeVisible();
  await row.getByTestId('remove-addon-repository').click();
  await decision.getByTestId('confirm-remove-addon-repository').click();

  await expect(row).toHaveCount(0);
  await expect.poll(() => {
    const database = openDatabase();
    try {
      return {
        installation: database
          .prepare('SELECT "SourceId" FROM "AddonInstallation" WHERE "AddonId" = ?')
          .get(FIXTURE_ADDON_ID),
        offers: database
          .prepare('SELECT COUNT(*) AS count FROM "AddonSourceOffer" WHERE "SourceId" = ?')
          .get(BUNDLE_REPOSITORY_ID),
        source: database
          .prepare('SELECT COUNT(*) AS count FROM "AddonSource" WHERE "Id" = ?')
          .get(BUNDLE_REPOSITORY_ID),
      };
    } finally {
      database.close();
    }
  }).toEqual({
    installation: { SourceId: null },
    offers: { count: 0 },
    source: { count: 0 },
  });
  expect(existsSync(sourceRoot)).toBe(false);
});

test('removes an uploaded repository bundle without JavaScript', async ({ browser, baseURL }) => {
  test.skip(!APP_STATE_DIR, 'E2E_APP_STATE_DIR is required.');
  seedBundleRepository();
  const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
  const page = await context.newPage();

  await page.goto('/settings/addons?view=sources');
  const row = page
    .getByTestId('addon-repository-row')
    .filter({ hasText: 'Uploaded fixture repository' });
  await row.getByTestId('remove-addon-repository').click();
  const decision = page.locator('#addon-remove-decision');
  await expect(decision).toContainText('Uploaded fixture repository');
  await decision.getByRole('link', { name: 'Cancel' }).click();
  await expect(row).toBeVisible();
  await row.getByTestId('remove-addon-repository').click();
  await decision.getByTestId('confirm-remove-addon-repository').click();
  await expect(row).toHaveCount(0);
  await context.close();

  const database = openDatabase();
  try {
    expect(
      database.prepare('SELECT COUNT(*) AS count FROM "AddonSource" WHERE "Id" = ?')
        .get(BUNDLE_REPOSITORY_ID),
    ).toEqual({ count: 0 });
    expect(
      database.prepare('SELECT "SourceId" FROM "AddonInstallation" WHERE "AddonId" = ?')
        .get(FIXTURE_ADDON_ID),
    ).toEqual({ SourceId: null });
  } finally {
    database.close();
  }
});

test('renders declarative panels and persists normal and secret-reference settings', async ({
  page,
}) => {
  await page.goto(`/settings/addons/${FIXTURE_ADDON_ID}`);
  await waitForHydration(page);
  await expect(page).toHaveURL(new RegExp(`/settings/addons/${FIXTURE_ADDON_ID}$`));
  await expect(page.getByTestId('addon-detail-page')).toContainText('Fixture add-on');
  await expect(page.getByText('Rendered by the ErsatzRS host.')).toBeVisible();
  const explanation = page.locator('#overview [data-testid="addon-permissions"] [data-help-disclosure]');
  await explanation.locator('summary').getByText('Show explanation', { exact: true }).click();
  await expect(explanation).toContainText('Capabilities:');
  await expect(explanation.locator('summary').getByText('Hide explanation', { exact: true })).toBeVisible();
  await explanation.locator('summary').click();
  await expect(explanation).not.toHaveAttribute('open');

  const labelSetting = page
    .getByTestId('addon-setting-row')
    .filter({ hasText: 'Display label' });
  await labelSetting.locator('input').fill('Configured value');
  await labelSetting.getByRole('button', { name: 'Save' }).click();
  await expect(labelSetting.getByRole('status')).toContainText('Saved.');

  await expect
    .poll(() => {
      const database = openDatabase();
      try {
        return database
          .prepare('SELECT "Value" FROM "AddonSetting" WHERE "AddonId" = ? AND "Key" = ?')
          .get(FIXTURE_ADDON_ID, 'DISPLAY_LABEL') as { Value: string } | undefined;
      } finally {
        database.close();
      }
    })
    .toEqual({ Value: 'Configured value' });

  const secretSetting = page
    .getByTestId('addon-setting-row')
    .filter({ hasText: 'API token reference' });
  await secretSetting.getByRole('combobox').selectOption('environment');
  await secretSetting.locator('input').fill('EXAMPLE_ADDON_TOKEN');
  await secretSetting.getByRole('button', { name: 'Save' }).click();
  await expect(secretSetting.getByRole('status')).toContainText('Saved.');

  await expect
    .poll(() => {
      const database = openDatabase();
      try {
        return database
          .prepare(`
            SELECT "Value", "ReferenceKind", "Reference"
            FROM "AddonSetting" WHERE "AddonId" = ? AND "Key" = ?
          `)
          .get(FIXTURE_ADDON_ID, 'API_TOKEN') as
          | { Value: string | null; ReferenceKind: string; Reference: string }
          | undefined;
      } finally {
        database.close();
      }
    })
    .toEqual({ Value: null, ReferenceKind: 'environment', Reference: 'EXAMPLE_ADDON_TOKEN' });
});

test('reviews proposed permissions for updates and installed permissions for enablement', async ({ page }) => {
  test.skip(!APP_STATE_DIR, 'Requires the isolated add-on state directory.');
  seedBundleRepository();
  const proposed = {
    ...manifest,
    version: '1.1.0',
    permissions: { ...manifest.permissions, network_hosts: ['new-access.example.invalid'] },
  };
  const db = openDatabase();
  try {
    db.prepare('UPDATE AddonInstallation SET TrustTier = ? WHERE AddonId = ?')
      .run('local', FIXTURE_ADDON_ID);
    db.prepare('UPDATE AddonSourceOffer SET Version = ?, ManifestJson = ? WHERE SourceId = ? AND AddonId = ?')
      .run(proposed.version, JSON.stringify(proposed), BUNDLE_REPOSITORY_ID, FIXTURE_ADDON_ID);
  } finally {
    db.close();
  }

  await page.goto(`/settings/addons/${FIXTURE_ADDON_ID}?source=${BUNDLE_REPOSITORY_ID}`);
  await waitForHydration(page);
  await page.getByRole('button', { name: 'Update', exact: true }).click();
  const update = page.getByRole('dialog', { name: /Update.*1\.1\.0/ });
  await expect(update.getByTestId('addon-permissions')).toContainText('new-access.example.invalid');
  await expect(update.getByTestId('addon-permissions')).not.toContainText('example.test');
  await update.getByRole('button', { name: 'Cancel', exact: true }).click();
  await page.getByRole('button', { name: 'Enable', exact: true }).click();
  const enable = page.getByRole('dialog');
  await expect(enable.getByTestId('addon-permissions')).toContainText('example.test');
  await expect(enable.getByTestId('addon-permissions')).not.toContainText('new-access.example.invalid');
  await enable.getByRole('button', { name: 'Cancel', exact: true }).click();

  await page.getByRole('button', { name: 'Update', exact: true }).click();
  await expect(update.getByTestId('addon-permissions')).toContainText('new-access.example.invalid');
  const refreshed = openDatabase();
  try {
    refreshed.prepare("INSERT OR REPLACE INTO ConfigElement (Key, Value) VALUES ('addons.allow_unverified_sources', 'true')").run();
    refreshed.prepare('UPDATE AddonSource SET StateRevision = StateRevision + 1 WHERE Id = ?')
      .run(BUNDLE_REPOSITORY_ID);
    refreshed.prepare('UPDATE AddonSourceOffer SET ManifestJson = ?, ContentSha256 = ? WHERE SourceId = ? AND AddonId = ?')
      .run(JSON.stringify({
        ...proposed,
        permissions: { ...proposed.permissions, network_hosts: ['later.example.invalid'] },
      }), '5'.repeat(64), BUNDLE_REPOSITORY_ID, FIXTURE_ADDON_ID);
  } finally {
    refreshed.close();
  }
  await update.getByRole('button', { name: 'Confirm', exact: true }).click();
  await expect(page.getByText('The source changed. Review its current state and submit again.', { exact: false }).first()).toBeVisible();
  const after = openDatabase();
  try {
    expect(after.prepare('SELECT Version, Enabled, ContentSha256 FROM AddonInstallation WHERE AddonId = ?')
      .get(FIXTURE_ADDON_ID)).toEqual({ Version: '1.0.0', Enabled: 0, ContentSha256: '1'.repeat(64) });
  } finally {
    after.close();
  }
  await page.reload();
  await waitForHydration(page);
  await page.getByRole('button', { name: 'Update', exact: true }).click();
  await expect(update.getByTestId('addon-permissions')).toContainText('later.example.invalid');
});

test('opens the canonical detail page and confirms unknown sources', async ({ page }) => {
  await page.goto('/settings/addons');
  await waitForHydration(page);
  const card = page.getByTestId('installed-addon-row').filter({ hasText: 'Fixture add-on' });
  await card.getByRole('link', { name: 'Settings' }).click();
  await expect(page).toHaveURL(new RegExp(`/settings/addons/${FIXTURE_ADDON_ID}$`));
  await expect(page.getByRole('heading', { name: 'Fixture add-on' })).toBeVisible();
  await waitForHydration(page);

  await page.goto('/settings/addons?view=sources');
  await waitForHydration(page);
  await allowUnknownAddonSources(page);
  await expect
    .poll(() => {
      const database = openDatabase();
      try {
        return database
          .prepare('SELECT "Value" FROM "ConfigElement" WHERE "Key" = ?')
          .get('addons.allow_unverified_sources') as { Value: string } | undefined;
      } finally {
        database.close();
      }
    })
    .toEqual({ Value: 'true' });
});

test('the setup drawer validates required fields and keeps activation a separate choice', async ({ page }) => {
  const db = openDatabase();
  try {
    db.prepare('UPDATE AddonInstallation SET ManifestJson = ? WHERE AddonId = ?').run(
      JSON.stringify({ ...manifest, settings: [{ ...manifest.settings[0], default: null }] }),
      FIXTURE_ADDON_ID,
    );
  } finally {
    db.close();
  }
  await page.setViewportSize({ width: 320, height: 800 });
  await page.goto('/settings/addons?search=' + FIXTURE_ADDON_ID);
  await waitForHydration(page);
  await page.getByTestId('installed-addon-row').getByRole('button', { name: /Configure/ }).click();
  const dialog = page.getByTestId('addon-action-drawer');
  const field = dialog.getByTestId('addon-setting-row');
  await field.getByRole('button', { name: 'Save' }).click();
  await expect(field.getByRole('status')).not.toBeEmpty();
  await field.getByRole('textbox').fill('Managed value');
  await field.getByRole('button', { name: 'Save' }).click();
  await expect(dialog.getByTestId('addon-action-confirm')).toHaveText('Enable');
  await expect(dialog.getByTestId('addon-action-confirm')).toBeInViewport();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('installed-addon-row')).toContainText('Disabled');
  await page.reload();
  await waitForHydration(page);
  await expect(page.getByTestId('installed-addon-row').getByRole('button', { name: /Enable/ })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
});

test('the drawer requires a fresh review when another window replaces the installed package', async ({ page }) => {
  await page.goto('/settings/addons?search=' + FIXTURE_ADDON_ID);
  await waitForHydration(page);
  const row = page.getByTestId('installed-addon-row');
  const dialog = page.getByTestId('addon-action-drawer');
  await row.getByRole('button', { name: /Enable/ }).click();
  await expect(dialog.getByTestId('addon-permissions')).toContainText('example.test');
  const db = openDatabase();
  try {
    db.prepare('UPDATE AddonInstallation SET ContentSha256 = ?, ManifestJson = ? WHERE AddonId = ?')
      .run('6'.repeat(64), JSON.stringify({
        ...manifest, permissions: { ...manifest.permissions, network_hosts: ['replacement.example.invalid'] },
      }), FIXTURE_ADDON_ID);
    await dialog.getByTestId('addon-action-confirm').click();
    await expect(dialog.getByRole('alert')).toContainText('The source changed.');
    expect(db.prepare('SELECT Enabled, LastCheckAt FROM AddonInstallation WHERE AddonId = ?')
      .get(FIXTURE_ADDON_ID)).toEqual({ Enabled: 0, LastCheckAt: null });
    await dialog.getByTestId('addon-action-confirm').click();
    await expect(dialog.getByTestId('addon-permissions')).toContainText('replacement.example.invalid');
    await expect(dialog.getByTestId('addon-action-confirm')).toHaveText('Enable');
    expect(db.prepare('SELECT Enabled FROM AddonInstallation WHERE AddonId = ?')
      .get(FIXTURE_ADDON_ID)?.Enabled).toBe(0);
  } finally {
    db.close();
  }
});

test('the update drawer shows the offered permissions and keeps the installed state separate', async ({ page }) => {
  test.skip(!APP_STATE_DIR, 'Requires the isolated add-on state directory.');
  seedBundleRepository();
  const proposed = {
    ...manifest,
    version: '1.1.0',
    permissions: { ...manifest.permissions, network_hosts: ['update.example.invalid'] },
  };
  const db = openDatabase();
  try {
    db.prepare("INSERT OR REPLACE INTO ConfigElement (Key, Value) VALUES ('addons.allow_unverified_sources', 'true')").run();
    db.prepare("UPDATE AddonInstallation SET TrustTier = 'local', Enabled = 1 WHERE AddonId = ?").run(FIXTURE_ADDON_ID);
    db.prepare('UPDATE AddonSourceOffer SET Version = ?, ManifestJson = ? WHERE SourceId = ? AND AddonId = ?')
      .run(proposed.version, JSON.stringify(proposed), BUNDLE_REPOSITORY_ID, FIXTURE_ADDON_ID);
  } finally {
    db.close();
  }
  await page.goto('/settings/addons?view=updates');
  await waitForHydration(page);
  const row = page.getByTestId('installed-addon-row').filter({ hasText: 'Fixture add-on' });
  await expect(row).toHaveCount(1);
  await expect(row).toContainText('Enabled');
  await expect(row).toContainText('1.0.0 → 1.1.0');
  await row.getByRole('button', { name: /Update/ }).click();
  const dialog = page.getByTestId('addon-action-drawer');
  await expect(dialog.getByTestId('addon-permissions')).toContainText('update.example.invalid');
  await expect(dialog.getByTestId('addon-permissions')).not.toContainText('example.test');
  await expect(dialog.getByTestId('addon-action-confirm')).toHaveText('Update');
  await page.keyboard.press('Escape');
  await expect(row.getByRole('button', { name: /Update/ })).toBeFocused();
  await expect(row).toContainText('Enabled');
});

test('installs and explicitly enables a package in the filtered manager without losing the list', async ({ page }, info) => {
  const addonId = `org.example.manager.${info.project.name}`;
  const zip = info.outputPath('manager.zip');
  mkdirSync(info.outputDir, { recursive: true });
  writeFixtureZip(zip, fixtureRepository(addonId, `${addonId}.repository`));
  await page.goto('/settings/addons');
  await waitForHydration(page);
  await page.locator('#addon-sources-trigger').click();
  await expect(page.getByRole('dialog')).toContainText('Install from file');
  await allowUnknownAddonSources(page);
  await reviewAddonFile(page, zip);
  await confirmAddonFile(page);
  await page.goto('/settings/addons?state=available&search=' + addonId);
  await waitForHydration(page);
  const manager = page.getByTestId('addons-settings-page');
  const dialog = page.getByTestId('addon-action-drawer');
  const enabled = () => {
    const db = openDatabase();
    try {
      return db.prepare('SELECT Enabled FROM AddonInstallation WHERE AddonId = ?').get(addonId)?.Enabled;
    } finally {
      db.close();
    }
  };
  await manager.getByTestId('available-addon-row').getByRole('button', { name: /Install/ }).click();
  await expect(dialog).toContainText('example.invalid');
  expect(enabled()).toBeUndefined();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  expect(enabled()).toBeUndefined();
  await manager.getByTestId('available-addon-row').getByRole('button', { name: /Install/ }).click();
  await dialog.getByTestId('addon-action-confirm').click();
  await expect(dialog).toContainText('Installation complete');
  expect(enabled()).toBe(0);
  await dialog.getByRole('button', { name: 'Later' }).click();
  await expect(manager.getByTestId('available-addon-row')).toHaveCount(0);
  await expect(page.locator('#addon-search')).toHaveValue(addonId);
  await expect(page.locator('#addon-state')).toHaveValue('available');
  await manager.getByTestId('addon-recent').getByRole('button', { name: /Enable/ }).click();
  await expect(dialog).toContainText('example.invalid');
  await dialog.getByTestId('addon-action-confirm').click();
  await expect.poll(enabled).toBe(1);
  await expect(dialog).toBeHidden();
  await page.locator('#addon-state').selectOption('enabled');
  await expect(manager.getByTestId('installed-addon-row')).toHaveCount(1);
  await expect(manager.getByTestId('installed-addon-row')).toContainText('Enabled');
  await expect(page.locator('#addon-search')).toHaveValue(addonId);
});

for (const viewport of [{ width: 800, height: 513 }, { width: 320, height: 800 }]) {
  test(`permission dialog keeps keyboard actions reachable at ${viewport.width}x${viewport.height}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto(`/settings/addons/${FIXTURE_ADDON_ID}`);
    await waitForHydration(page);
    const trigger = page.getByRole('button', { name: 'Enable', exact: true });
    await trigger.focus();
    await page.keyboard.press('Enter');
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();
    await dialog.getByText('Technical details', { exact: true }).click();
    const bounds = await dialog.boundingBox();
    expect(bounds!.y).toBeGreaterThanOrEqual(0);
    expect(bounds!.y + bounds!.height).toBeLessThanOrEqual(viewport.height);
    const confirm = dialog.getByRole('button', { name: 'Confirm', exact: true });
    await expect(confirm).toBeInViewport();
    await confirm.focus();
    await page.keyboard.press('Tab');
    expect(await dialog.evaluate(element => element.contains(document.activeElement))).toBe(true);
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await expect(trigger).toBeFocused();
  });
}

for (const viewport of [{ width: 800, height: 513 }, { width: 320, height: 800 }]) {
  test(`uploads a repository then explicitly installs and enables at ${viewport.width}x${viewport.height}`, async ({ page }, info) => {
    test.setTimeout(120000);
    const addonId = `org.example.dogfood.${info.project.name}-${viewport.width}`;
    const repoId = `${addonId}.repository`;
    const zip = info.outputPath('repository.zip');
    mkdirSync(info.outputDir, { recursive: true });
    writeFixtureZip(zip, fixtureRepository(addonId, repoId));
    await page.setViewportSize(viewport);
    await page.goto('/settings/addons?view=sources');
    await waitForHydration(page);
    await allowUnknownAddonSources(page);
    await reviewAddonFile(page, zip);
    const review = page.locator('#addon-file-review');
    await expect(review).toContainText('Dogfood repository');
    await expect(review).toContainText('1');
    const installed = () => {
      const db = openDatabase();
      try { return db.prepare('SELECT Enabled FROM AddonInstallation WHERE AddonId=?').get(addonId); }
      finally { db.close(); }
    };
    expect(installed()).toBeUndefined();
    await confirmAddonFile(page);
    await page.locator('#install-from-file a[href*="view=browse"]').click();
    await waitForHydration(page);
    await page.getByTestId('available-addon-row').filter({ hasText: 'Dogfood fixture' }).getByRole('link').click();
    await waitForHydration(page);
    const install = page.getByRole('button', { name: 'Install', exact: true });
    await install.focus();
    await page.keyboard.press('Enter');
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByRole('button', { name: 'Confirm', exact: true })).toBeInViewport();
    await dialog.getByRole('button', { name: 'Confirm', exact: true }).focus();
    await Promise.all([
      page.waitForEvent('framenavigated', frame => frame === page.mainFrame()),
      page.keyboard.press('Enter'),
    ]);
    await expect.poll(installed).toEqual({ Enabled: 0 });
    // Installation reloads the same URL after committing. Check hydration in
    // that new document, not the still-visible pre-installation page.
    await page.waitForLoadState('load');
    await expect(page.getByRole('button', { name: 'Enable', exact: true })).toBeVisible();
    await waitForHydration(page);
    await page.getByRole('button', { name: 'Enable', exact: true }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Confirm', exact: true }).click();
    await expect.poll(installed).toEqual({ Enabled: 1 });
  });
}

for (const javaScriptEnabled of [true, false]) {
  test(`reviews either ZIP and recovers from wrong files with JavaScript=${javaScriptEnabled}`, async ({ browser, baseURL }, info) => {
    const context = await browser.newContext({ baseURL, javaScriptEnabled });
    try {
      const page = await context.newPage();
      const addonId = `org.example.file.${info.project.name}-${javaScriptEnabled ? 'js' : 'native'}`;
      const repositoryId = `${addonId}.repository`;
      const zip = info.outputPath('selection.zip');
      mkdirSync(info.outputDir, { recursive: true });
      const sources = '/settings/addons?view=sources';
      const review = page.locator('#addon-file-review');
      const installed = () => {
        const db = openDatabase();
        try { return db.prepare('SELECT Enabled, Version FROM AddonInstallation WHERE AddonId = ?').get(addonId); }
        finally { db.close(); }
      };
      const offered = () => {
        const db = openDatabase();
        try { return db.prepare('SELECT Version FROM AddonSourceOffer WHERE SourceId = ? AND AddonId = ?').get(repositoryId, addonId); }
        finally { db.close(); }
      };

      await page.goto(sources);
      await page.getByTestId('allow-unknown-sources').click();
      await page.locator('#addon-trust-decision').getByRole('link', { name: 'Cancel' }).click();
      await expect(page.locator('#install-from-file input[type=file]')).toBeDisabled();
      await allowUnknownAddonSources(page);

      writeFixtureZip(zip, { 'notes.txt': 'No add-on manifest.' });
      await reviewAddonFile(page, zip);
      await expect(page.getByRole('alert').filter({ hasText: /zip/i })).toBeVisible();
      expect(installed()).toBeUndefined();
      expect(offered()).toBeUndefined();

      writeFixtureZip(zip, fixtureRepository(addonId, repositoryId));
      await reviewAddonFile(page, zip);
      await expect(review).toContainText('Dogfood repository');
      expect(offered()).toBeUndefined();
      await review.locator('form[action$="/cancel"] button').click();
      expect(offered()).toBeUndefined();
      await reviewAddonFile(page, zip);
      await confirmAddonFile(page);
      await expect.poll(offered).toEqual({ Version: '1.0.0' });
      expect(installed()).toBeUndefined();

      await page.goto(sources);
      writeFixtureZip(zip, fixturePackage(addonId));
      await reviewAddonFile(page, zip);
      await expect(review).toContainText('Dogfood fixture');
      await expect(review).toContainText('example.invalid');
      const policyPage = await context.newPage();
      await policyPage.goto(sources);
      await policyPage.locator('#install-from-file form[action$="/unknown-sources"] button').click();
      await expect(policyPage.locator('#install-from-file input[type=file]')).toBeDisabled();
      await confirmAddonFile(page);
      expect(installed()).toBeUndefined();
      await expect(page.getByRole('alert')).toContainText(/unknown sources/i);
      await policyPage.close();
      const token = new URL(page.url()).searchParams.get('review');
      expect(token).toBeTruthy();
      await page.getByTestId('allow-unknown-sources').click();
      await page.getByTestId('confirm-unknown-sources').click();
      await expect(review).toContainText('Dogfood fixture');
      expect(new URL(page.url()).searchParams.get('review')).toBe(token);
      await review.locator('form[action$="/cancel"] button').click();
      expect(installed()).toBeUndefined();
      await reviewAddonFile(page, zip);
      await confirmAddonFile(page);
      await expect.poll(installed).toEqual({ Enabled: 0, Version: '1.0.0' });
      await expect(page).toHaveURL(new RegExp(`/settings/addons/${addonId}(?:[?#]|$)`));
    } finally {
      await context.close();
    }
  });
}
