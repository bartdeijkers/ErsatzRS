import { expect, test } from '@playwright/test';
import { readdir } from 'node:fs/promises';
import { join } from 'node:path';

for (const javaScriptEnabled of [true, false]) {
  test.describe(`logging settings with JavaScript ${javaScriptEnabled ? 'on' : 'off'}`, () => {
    test.use({ javaScriptEnabled });

    test('rotate the server log and apply retention without a restart', async ({ page }) => {
      // Only the isolated wrapper may lower retention and remove its own old logs.
      const root = process.env.E2E_APP_DATA_DIR;
      test.skip(!root, 'requires the isolated Playwright server');
      const logs = join(root!, 'logs');
      const archives = async () =>
        (await readdir(logs)).filter((name) => /^ErsatzRS\.\d{20}\.log$/.test(name));

      await page.goto('/settings/logging');
      const form = page.locator('form[action="/admin-api/settings/logging/save"]');
      const events = form.locator('input[name="events_per_file"]');
      const files = form.locator('input[name="retained_files"]');
      const http = form.locator('select[name="http_minimum_log_level"]');
      await expect(events).toHaveValue('10000');
      await expect(files).toHaveValue('50');
      const previous = await http.inputValue();
      const save = async (count: string, keep: string, level: string) => {
        await events.fill(count);
        await files.fill(keep);
        await http.selectOption(level);
        await Promise.all([
          page.waitForResponse((response) =>
            response.url().endsWith('/admin-api/settings/logging/save') &&
            response.request().method() === 'POST',
          ),
          form.locator('button[type="submit"]').click(),
        ]);
        await expect(page).toHaveURL(/\/settings\/logging$/);
        await page.reload();
        await expect(events).toHaveValue(count);
        await expect(files).toHaveValue(keep);
      };

      try {
        await events.fill('0');
        await expect(form.locator('input:invalid')).toHaveCount(1);
        await save('4', '3', 'Debug');
        for (let i = 0; i < 10; i++) {
          await page.request.get('/healthz');
        }
        await expect.poll(async () => (await archives()).length).toBe(2);
        await save('10000', '1', previous);
        await expect.poll(archives).toEqual([]);
        await expect.poll(() => readdir(logs)).toContain('ErsatzRS.log');
      } finally {
        await page.goto('/settings/logging');
        await save('10000', '50', previous);
      }
    });
  });
}
