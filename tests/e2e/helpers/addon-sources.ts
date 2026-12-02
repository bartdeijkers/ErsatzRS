import { expect, type Page } from '@playwright/test';

export async function allowUnknownAddonSources(page: Page) {
  await page.getByTestId('allow-unknown-sources').click();
  const decision = page.locator('#addon-trust-decision');
  await expect(decision).toBeVisible();
  await decision.getByTestId('confirm-unknown-sources').click();
  await expect(page.locator('#install-from-file input[type=file]')).toBeEnabled();
}

export async function reviewAddonFile(page: Page, path: string) {
  const section = page.locator('#install-from-file');
  await section.locator('input[type=file]').setInputFiles(path);
  await section.getByRole('button', { name: 'Review file', exact: true }).click();
}

export async function confirmAddonFile(page: Page) {
  await page.locator('#addon-file-review form[action$="/confirm"] button').click();
}

// Qualification fixtures supply their own official-named checkout or ZIP.
// Release that identity in the disposable profile before attaching local offers.
export async function releaseBundledAddonSource(page: Page) {
  const official = page.locator('#official-source');
  const remove = official.getByRole('link', { name: 'Remove source', exact: true });
  if (await remove.isVisible()) {
    await remove.click();
    await official.getByRole('button', { name: 'Remove source', exact: true }).click();
    await expect(official.getByRole('button', { name: 'Use official repository' })).toBeVisible();
  }
}
