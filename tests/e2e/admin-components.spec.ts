import { expect, test } from '@playwright/test';
import { waitForHydration } from './hydration';

test('the component gallery is opt-in and its examples hydrate', async ({ page }) => {
  if (!/^(1|true|yes|on)$/i.test(process.env.ERSATZRS_ENABLE_DEVELOPMENT_ROUTES?.trim() ?? '')) {
    // Firefox rejects document navigation to a zero-length 404 response.
    const response = await page.request.get('/dev/components', { maxRedirects: 0 });
    expect(response.status()).toBe(404);
    return;
  }

  await page.goto('/dev/components');
  await page.request.post('/admin-api/settings/ui/save', {
    form: { language: 'en-us', is_dark_mode: 'true' }, maxRedirects: 0,
  });
  await page.reload();
  await waitForHydration(page);
  await expect(page.locator('tbody tr')).toHaveCount(5);
  await page.locator('[data-pagination] button').last().click();
  await expect(page.locator('tbody tr')).toHaveCount(2);
  for (const [id, name] of [['dev-example-dialog', 'Open Modal'], ['dev-delete-dialog', 'Delete Dialog']]) {
    const opener = page.getByRole('button', { name, exact: true });
    await opener.press('Enter');
    await expect(page.locator(`#${id} [data-modal-panel]`)).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(opener).toBeFocused();
  }
});
