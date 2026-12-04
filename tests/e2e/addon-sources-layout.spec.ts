import { expect, test, type Page } from '@playwright/test';
import { waitForHydration } from './hydration';

test.skip(!process.env.E2E_DB_PATH, 'Requires the disposable admin host.');
test.describe.configure({ mode: 'serial' });

const cultures = {
  'en-us': 'Official repository', 'de-de': 'Offizielles Repository',
  'es-419': 'Repositorio oficial', 'es-es': 'Repositorio oficial',
  'fr-fr': 'Dépôt officiel', 'it-it': 'Repository ufficiale',
  'nl': 'Officiële repository', 'pl': 'Oficjalne repozytorium',
  'pt-br': 'Repositório oficial',
};

async function openSources(page: Page, language: string, dark: boolean) {
  const saved = await page.request.post('/admin-api/settings/ui/save', {
    form: { language, is_dark_mode: String(dark) }, maxRedirects: 0,
  });
  expect(saved.status()).toBeLessThan(400);
  await page.goto('/settings/addons?view=sources');
  await waitForHydration(page);
}

async function sourceContrastFailures(page: Page) {
  return page.evaluate(() => {
    // Let the browser convert computed colors (including color-mix) to sRGB.
    const ctx = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!;
    const rgba = (color: string) => {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = color;
      ctx.fillRect(0, 0, 1, 1);
      return Array.from(ctx.getImageData(0, 0, 1, 1).data);
    };
    const over = (fg: number[], bg: number[]) =>
      bg.map((channel, i) => (fg[i] * fg[3] + channel * (255 - fg[3])) / 255);
    const luminance = (rgb: number[]) => rgb.map(c => c / 255)
      .map(c => c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
      .reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i], 0);
    const failures: string[] = [];
    const scope = '#official-source, #install-from-file, #local-repositories, #addon-source-advanced';
    for (const root of document.querySelectorAll(scope)) {
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      while (walker.nextNode()) {
        const node = walker.currentNode;
        const el = node.parentElement!;
        const text = node.textContent?.trim();
        if (!text || el.closest(':disabled, [hidden], [aria-disabled=true]')) continue;
        const range = document.createRange();
        range.selectNodeContents(node);
        if (!range.getBoundingClientRect().width) continue;
        const style = getComputedStyle(el);
        if (style.visibility !== 'visible') continue;
        const layers: number[][] = [];
        for (let ancestor: Element | null = el; ancestor; ancestor = ancestor.parentElement) {
          const color = rgba(getComputedStyle(ancestor).backgroundColor);
          layers.push(color);
          if (color[3] === 255) break;
        }
        const background = layers.reverse().reduce((bg, fg) => over(fg, bg), [255, 255, 255]);
        const fg = luminance(over(rgba(style.color), background)), bg = luminance(background);
        const ratio = (Math.max(fg, bg) + 0.05) / (Math.min(fg, bg) + 0.05);
        const size = parseFloat(style.fontSize);
        const large = size >= 24 || (size >= 18.67 && Number(style.fontWeight) >= 700);
        if (ratio < (large ? 3 : 4.5)) failures.push(`${text.slice(0, 60)}: ${ratio.toFixed(2)}`);
      }
    }
    return failures;
  });
}

test('Sources renders every admin culture and a single labelled ZIP control', async ({ page }) => {
  try {
    for (const [language, heading] of Object.entries(cultures)) {
      await openSources(page, language, true);
      await expect(page.locator('#official-source').getByRole('heading', { name: heading })).toBeVisible();
      const zip = page.locator('#install-from-file input[type=file]');
      await expect(zip).toHaveCount(1);
      await expect(zip).toHaveAccessibleName(/\S+/);
      await expect(page.locator('#official-auto')).toHaveAccessibleName(/\S+/);
    }
  } finally { await openSources(page, 'en-us', true); }
});

for (const dark of [true, false]) {
  test(`Sources controls have sufficient contrast and reflow at 320px and 200% zoom (dark=${dark})`, async ({ page }) => {
    await openSources(page, 'en-us', dark);
    const advanced = page.locator('details#addon-source-advanced');
    const trigger = advanced.locator('summary');
    await trigger.focus();
    await page.keyboard.press('Enter');
    await expect(trigger).toBeFocused();
    await expect(advanced).toHaveAttribute('open', '');
    await expect.poll(() => trigger.evaluate(el => getComputedStyle(el).outlineStyle)).not.toBe('none');
    for (const [width, zoom] of [[320, 1], [1280, 2]]) {
      await page.setViewportSize({ width, height: 900 });
      await page.evaluate(factor => { document.documentElement.style.zoom = String(factor); }, zoom);
      const overflow = await page.evaluate(() => {
        const viewport = document.documentElement.clientWidth;
        const roots = document.querySelectorAll('#official-source, #install-from-file, #local-repositories, #addon-source-advanced');
        const offenders: string[] = [];
        for (const root of roots) {
          for (const el of [root, ...root.querySelectorAll('input, button, a, summary, code, label')]) {
            if (!el.getClientRects().length) continue;
            const rect = el.getBoundingClientRect();
            if (rect.left < -1 || rect.right > innerWidth + 1) offenders.push(el.tagName + ' ' + rect.right);
          }
        }
        // CSS zoom changes the layout viewport in some engines, while DOMRect
        // is expressed in screen CSS pixels. Compare document widths in layout units.
        return { offenders, extra: document.documentElement.scrollWidth - viewport };
      });
      expect(overflow.offenders).toEqual([]);
      expect(overflow.extra).toBeLessThanOrEqual(1);
      expect(await sourceContrastFailures(page)).toEqual([]);
    }
  });
}
