import { expect, type Page } from '@playwright/test';

export async function openHealthGroup(page: Page, status: 'Info' | 'Pass') {
  const panel = page.locator(`details[data-health-group="${status}"]`);
  const summary = panel.locator(':scope > summary');
  await expect(summary).toBeVisible();
  if (await panel.getAttribute('open') === null) await summary.click();
  await expect(panel).toHaveAttribute('open', '');
}
