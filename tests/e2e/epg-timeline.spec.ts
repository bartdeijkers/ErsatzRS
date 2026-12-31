import { expect, test, type Locator, type Page } from '@playwright/test';
import { waitForHydration } from './hydration';

const endpoint = '**/admin-api/get_epg_preview_data*';
const midnight = Date.parse('2026-01-02T00:00:00Z');
const at = (minute: number) => new Date(midnight + minute * 60_000).toISOString();

// Use the server's 26-hour projection with programmes crossing both edges.
// The gap and the two adjacent programmes have distinct, non-rounded durations.
function projection(name = 'Night station') {
  const programme = (id: number, title: string, start: number, finish: number, filler = 0) => ({
    id, title, start: at(start), finish: at(finish), filler_kind: filler,
    is_gap: title === '', is_current: title !== '' && start <= 30 && finish > 30,
  });
  const schedule = [
    programme(1, 'Opening', -120, -39, 1),
    programme(2, 'Across midnight', -39, 6),
    programme(3, '', 6, 52),
    programme(4, 'Late feature', 52, 142),
    programme(5, 'Daytime', 142, 1439),
    programme(6, 'Closing', 1439, 1500),
  ];
  return {
    generated_at: at(30), window_start: at(-90), window_finish: at(1470),
    channels: Array.from({ length: 20 }, (_, i) => ({
      id: 401 + i, number: String(i + 1), name: i === 0 ? name : `Station ${i + 1}`,
      logo_url: 'data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg"/%3E',
      ffmpeg_profile_name: 'Default', streaming_mode: 0, is_active: i === 0,
      programmes: i === 0 ? schedule : [],
    })),
  };
}

async function useEnglish(page: Page) {
  test.skip(!process.env.E2E_DB_PATH, 'Requires the disposable browser test database');
  await page.request.post('/admin-api/settings/ui/save', {
    form: { language: 'en-us', is_dark_mode: 'true' }, maxRedirects: 0,
  });
}

async function openGuide(page: Page) {
  await useEnglish(page);
  await page.goto('/epg');
  await waitForHydration(page);
  const grid = page.getByRole('grid');
  await expect(grid.getByRole('gridcell')).toHaveCount(6);
  await expect(grid.getByRole('rowheader').first()).toHaveAttribute('href', '/channels/401/watch');
  return grid;
}

async function timeline(grid: Locator) {
  return grid.evaluate(el => {
    const box = (selector: string) => el.querySelector(selector)!.getBoundingClientRect();
    const column = box('[role="columnheader"]');
    const track = box('[data-epg-time-track]');
    const scale = track.width / (26 * 60);
    return {
      scroll: el.scrollLeft,
      max: el.scrollWidth - el.clientWidth,
      viewport: el.clientWidth - column.width,
      center: (el.scrollLeft + (el.clientWidth - column.width) / 2) / scale,
      marker: box('[data-epg-time-track] [data-epg-now-line]').left - track.left,
      scale,
      cells: Array.from(el.querySelectorAll('[role="gridcell"]'), cell => {
        const { left, width } = cell.getBoundingClientRect();
        return { x: left - track.left, width };
      }),
    };
  });
}

async function checkGeometry(grid: Locator, percent: number) {
  const { scale, marker, cells, viewport } = await timeline(grid);
  expect(viewport).toBeGreaterThan(0);
  expect(scale).toBeCloseTo(6 * percent / 100);
  const [opening, short, gap, feature, , closing] = cells;
  expect(opening.x).toBeCloseTo(0);
  expect(opening.width).toBeCloseTo(51 * scale);
  expect(short.x).toBeCloseTo(51 * scale);
  expect(short.width).toBeCloseTo(45 * scale);
  expect(feature.width).toBeCloseTo(2 * short.width);
  expect(gap.x).toBeCloseTo(short.x + short.width);
  expect(gap.width).toBeCloseTo(46 * scale);
  expect(feature.x).toBeCloseTo(gap.x + gap.width);
  expect(Math.abs(marker - 120 * scale)).toBeLessThanOrEqual(1);
  expect(marker).toBeGreaterThan(gap.x);
  expect(marker).toBeLessThan(feature.x);
  expect(closing.width).toBeCloseTo(31 * scale);
  expect(closing.x + closing.width).toBeCloseTo(26 * 60 * scale);
}

for (const [timezoneId, width, starts, ends, tick] of [
  ['UTC', 1280, '23:21', '00:06', '00:00'],
  ['Asia/Kathmandu', 320, '05:06', '05:51', '06:00'],
] as const) {
  test.describe(`Guide in ${timezoneId}`, () => {
    test.use({ timezoneId, viewport: { width, height: 800 }, reducedMotion: 'reduce' });

    test('programme times, clipping, gaps and zoom share one timeline', async ({ page }) => {
      await page.route(endpoint, route => route.fulfill({ json: projection() }));
      const grid = await openGuide(page);
      const short = grid.getByRole('gridcell').nth(1);
      await expect(short).toContainText('Across midnight');
      await expect(short).toContainText(starts);
      await expect(short).toContainText(ends);
      // The pinned channel width must not be subtracted from every programme.
      const title = short.locator('strong');
      await expect(title).toBeVisible();
      expect(await title.evaluate(el => el.clientWidth >= 80 && getComputedStyle(el).clipPath === 'none')).toBe(true);
      await expect(grid.locator('[data-epg-time-track]')).toContainText(tick);
      await expect(grid.getByRole('gridcell').nth(2)).toHaveAttribute('data-gap', 'true');
      await expect(grid.getByRole('gridcell').first()).toHaveAttribute('data-filler-kind', '1');
      await checkGeometry(grid, 100);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);

      const { max } = await timeline(grid);
      await grid.press('End');
      await expect.poll(async () => (await timeline(grid)).scroll).toBe(max);
      await page.getByRole('button', { name: 'Now', exact: true }).click();
      const current = await timeline(grid);
      expect(current.marker - current.scroll).toBeGreaterThan(0);
      expect(current.marker - current.scroll).toBeLessThan(current.viewport);
      await grid.press('Home');
      await expect.poll(async () => (await timeline(grid)).scroll).toBe(0);
      await grid.press('ArrowRight');
      await expect.poll(async () => (await timeline(grid)).scroll).toBe(15 * 6);
      await grid.press('ArrowLeft');
      await expect.poll(async () => (await timeline(grid)).scroll).toBe(0);

      // Start away from the bounds so neither zoom step clamps the centre.
      await grid.evaluate(el => el.scrollTo({ left: 1800, behavior: 'instant' }));
      const { center } = await timeline(grid);
      await page.getByRole('button', { name: 'Zoom in', exact: true }).click();
      await expect(page.locator('[data-zoom-value]')).toHaveText('110%');
      await expect.poll(async () => Math.abs((await timeline(grid)).center - center)).toBeLessThan(1);
      await page.getByRole('button', { name: 'Zoom out', exact: true }).click();
      await expect(page.locator('[data-zoom-value]')).toHaveText('100%');
      await expect.poll(async () => Math.abs((await timeline(grid)).center - center)).toBeLessThan(1);
      for (const [key, percent] of [['Home', 50], ['End', 200]] as const) {
        await page.getByRole('slider').press(key);
        await expect(page.locator('[data-zoom-value]')).toHaveText(`${percent}%`);
        await expect.poll(async () => Math.abs((await timeline(grid)).center - center)).toBeLessThan(1);
        await checkGeometry(grid, percent);
      }
    });
  });
}

test('block names are local to each channel and survive refresh and reopening', async ({ page }) => {
  await page.clock.install({ time: at(30) });
  await useEnglish(page);
  await page.setViewportSize({ width: 2560, height: 1100 });
  let requests = 0;
  await page.route(endpoint, route => {
    requests++;
    const data = projection('Music');
    const clips = Array.from({ length: 12 }, (_, i) => ({
      id: i + 1, title: `Clip ${i + 1}`, start: at(i * 5), finish: at(i * 5 + 5),
      filler_kind: 0, is_gap: false, is_current: i === 6,
    }));
    const block = { ...clips[0], title: `Music hour ${requests}`, finish: at(60), is_current: true };
    const channels = data.channels.map((channel, index) => index < 2
      ? { ...channel, programmes: clips, block_programmes: [block] } : channel);
    return route.fulfill({ json: { ...data, channels } });
  });
  await page.goto('/epg');
  await waitForHydration(page);
  const grid = page.getByRole('grid');
  const first = grid.locator('[data-channel-id="401"]');
  const second = grid.locator('[data-channel-id="402"]');
  const toggle = first.getByRole('switch', { name: 'Block names · Music' });
  await expect(grid.getByRole('switch')).toHaveCount(2);
  await expect(toggle).not.toBeChecked();
  await expect(first.getByRole('gridcell')).toHaveCount(12);
  await expect(first.getByRole('gridcell').first()).toHaveAttribute('title', /Clip 1 · /);
  await toggle.focus();
  await page.keyboard.press('Space');
  await expect(toggle).toBeChecked();
  await expect(first.getByRole('gridcell')).toHaveCount(1);
  await expect(first.locator('[aria-current="time"]')).toContainText('Music hour 1');
  await expect(second.getByRole('gridcell')).toHaveCount(12);
  await expect(second.getByRole('switch')).not.toBeChecked();
  expect(requests).toBe(1);
  const { cells } = await timeline(grid);
  expect(cells[0].x).toBeCloseTo(90 * 6);
  expect(cells[0].width).toBeCloseTo(60 * 6);
  expect(cells[1].width).toBeCloseTo(5 * 6);
  await page.clock.fastForward(30_001);
  await expect(first.getByRole('gridcell')).toContainText('Music hour 2');
  await page.reload();
  await waitForHydration(page);
  await expect(toggle).toBeChecked();
  await expect(first.getByRole('gridcell')).toContainText('Music hour 3');
  await expect(second.getByRole('switch')).not.toBeChecked();
  await page.setViewportSize({ width: 320, height: 800 });
  await toggle.click();
  await expect(first.getByRole('gridcell')).toHaveCount(12);
  await expect(first.locator('[aria-current="time"]')).toContainText('Clip 7');
  await expect(first.getByRole('rowheader')).toHaveAttribute('href', '/channels/401/watch');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  await page.reload();
  await expect(toggle).not.toBeChecked();
  await expect(first.getByRole('gridcell')).toHaveCount(12);
});

test('a failed 30-second refresh retains the last guide and recovers in place', async ({ page }) => {
  await page.clock.install({ time: at(30) });
  let requests = 0;
  await page.route(endpoint, route => {
    requests++;
    if (requests === 2) return route.fulfill({ status: 503, body: 'Temporary guide outage' });
    return route.fulfill({ json: projection(requests === 1 ? 'Initial' : 'Recovered') });
  });
  const grid = await openGuide(page);
  const station = grid.getByRole('rowheader').first();
  await expect(station).toContainText('Initial');
  const pinned = () => grid.evaluate(el => [
    el.querySelector('[role="rowheader"]')!.getBoundingClientRect().left,
    el.querySelector('[data-epg-time-track]')!.getBoundingClientRect().top,
  ]);
  const initial = await pinned();
  await grid.evaluate(el => el.scrollTo({ left: 1000, top: 200, behavior: 'instant' }));
  const position = () => grid.evaluate(el => [el.scrollLeft, el.scrollTop]);
  expect(await position()).toEqual([1000, 200]);
  expect(await pinned()).toEqual(initial);
  const alert = page.locator('[data-epg-preview-route]').getByRole('alert');
  await page.clock.fastForward(30_001);
  await expect(alert).toBeVisible();
  await expect(page.locator('[data-epg-clock]')).toBeHidden();
  await expect(station).toContainText('Initial');
  expect(await position()).toEqual([1000, 200]);
  await page.clock.fastForward(30_001);
  await expect(station).toContainText('Recovered');
  await expect(alert).toBeHidden();
  await expect(page.locator('[data-epg-clock]')).toBeVisible();
  expect(requests).toBe(3);
  expect(await position()).toEqual([1000, 200]);
});

test('first guide failure clears loading, then distinguishes live channels from current programmes', async ({ page }) => {
  await page.clock.install({ time: at(30) });
  const data = projection();
  data.channels[0].number = '8868';
  data.channels[0].name = 'Night station with a long name';
  data.channels[1].programmes = [{
    ...data.channels[0].programmes[0], start: at(0), finish: at(60), is_current: true,
  }];
  let failed = false;
  await page.route(endpoint, route => {
    if (failed) return route.fulfill({ json: data });
    failed = true;
    return route.fulfill({ status: 503, body: 'Temporary guide outage' });
  });
  await useEnglish(page);
  await page.goto('/epg');
  await waitForHydration(page);
  const alert = page.locator('[data-epg-preview-route]').getByRole('alert');
  await expect(alert).toBeVisible();
  await expect(page.locator('[data-epg-clock]')).toBeHidden();
  await page.clock.fastForward(30_001);
  await expect(alert).toBeHidden();
  const live = page.locator('[data-channel-id="401"]');
  await expect(live.getByRole('rowheader')).toHaveAccessibleName(/Live/);
  const number = live.getByText('8868', { exact: true });
  expect(await number.evaluate(el => el.getBoundingClientRect().height <= parseFloat(getComputedStyle(el).lineHeight) + 1)).toBe(true);
  await expect(live.locator('[aria-current="time"]')).toHaveCount(0);
  const off = page.locator('[data-channel-id="402"]');
  await expect(off.getByRole('rowheader')).not.toHaveAccessibleName(/Live/);
  await expect(off.locator('[aria-current="time"]')).toContainText('Opening');
});

test('channel watch waits for data and skips history during a gap', async ({ page }) => {
  await useEnglish(page);
  await page.clock.install({ time: at(30) });
  const { channels, ...window } = projection();
  const watch = { ...window, ...channels[0], availability: 'NotCurrentlyAiring' };
  let release!: () => void;
  const ready = new Promise<void>(resolve => { release = resolve; });
  await page.route('**/admin-api/get_channel_watch_data*', async route => {
    await ready;
    await route.fulfill({ json: watch });
  });
  await page.goto('/channels/401/watch');
  await waitForHydration(page);
  const view = page.locator('[data-channel-watch-route]');
  try {
    await expect(view.locator(':scope > [role="status"]')).toBeVisible();
    await expect(view.locator('header button')).toBeDisabled();
    await expect(view.locator('[data-watch-preview-region]')).toBeHidden();
  } finally {
    release();
  }
  const next = view.locator('article').nth(1).locator('strong');
  await expect(next).toHaveText('Late feature');
  await expect(view.locator('[data-preview-status]')).toBeHidden();
  watch.programmes = watch.programmes.slice(0, 3);
  await page.clock.fastForward(30_001);
  await expect(next).toHaveText('No programming is scheduled in this window.');
});

test('the guide explains the JavaScript requirement without showing inactive controls', async ({ browser, baseURL }) => {
  const context = await browser.newContext({ baseURL, javaScriptEnabled: false });
  try {
    const page = await context.newPage();
    await page.goto('/epg');
    await expect(page.getByRole('main').getByRole('heading', { level: 1 })).toHaveCount(1);
    await expect(page.getByRole('main').getByText(/JavaScript/i).first()).toBeVisible();
    await expect(page.getByRole('grid')).toHaveCount(0);
    await expect(page.getByRole('slider')).toHaveCount(0);
  } finally {
    await context.close();
  }
});
