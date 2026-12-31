import { Browser, expect, Locator, Page, TestInfo, test } from '@playwright/test';

function uniqueName(prefix: string): string {
  return `${prefix} ${Date.now()} ${Math.floor(Math.random() * 10_000)}`;
}

function screenshotPath(testInfo: TestInfo, name: string): string {
  return `test-results/${name}-${testInfo.project.name}.png`;
}

async function forceEnglish(page: Page): Promise<void> {
  await page.request.post('/admin-api/settings/ui/save', {
    form: {
      is_dark_mode: 'true',
      language: 'en-us',
    },
    maxRedirects: 0,
  });
}

async function waitForHydration(page: Page): Promise<void> {
  await expect
    .poll(
      () =>
        page.evaluate(
          () =>
            (window as Window & { __ersatzrs_hydrated?: boolean })
              .__ersatzrs_hydrated === true,
        ),
      { timeout: 15_000 },
    )
    .toBe(true);
}

// Error surfaces are `role="alert"`, but so are toasts. Benign info/success
// toasts are not page errors and can appear unbidden - the startup "FFmpeg
// runtime downloaded" notification fires once per browser session whenever the
// host acquired a managed runtime instead of using an operator override. Keep
// failing on error/warning toasts and on any non-toast alert.
const ERROR_SURFACE_SELECTOR =
  '[role="alert"]:not([data-toast-id]), [role="alert"][data-toast-severity="error"], [role="alert"][data-toast-severity="warning"]';

async function expectNoRuntimeErrors(page: Page, runtimeErrors: string[]): Promise<void> {
  await expect(page.locator(ERROR_SURFACE_SELECTOR)).toHaveCount(0);
  expect(runtimeErrors).toEqual([]);
}

async function waitForOption(page: Page, label: string): Promise<void> {
  await expect
    .poll(async () => page.locator('option').filter({ hasText: label }).count())
    .toBeGreaterThan(0);
}

async function fillStable(locator: Locator, value: string): Promise<void> {
  await expect
    .poll(async () => {
      await locator.fill(value);
      return locator.inputValue();
    })
    .toBe(value);
}

function scheduleItemControl(
  page: Page,
  label: string,
  control: 'input' | 'select',
): Locator {
  return page
    .locator('form[class^="item-editor"] label')
    .filter({ hasText: label })
    .locator(control)
    .first();
}

async function clickUntilVisible(
  page: Page,
  trigger: Locator,
  target: Locator,
  timeoutMs = 15_000,
): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  let lastError: unknown;

  while (Date.now() < deadline) {
    await expect(trigger).toBeEnabled();
    await trigger.click();
    try {
      await expect(target).toBeVisible({ timeout: 1_000 });
      return;
    } catch (error) {
      lastError = error;
      await page.waitForTimeout(250);
    }
  }

  if (lastError instanceof Error) {
    throw lastError;
  }
  throw new Error('Timed out waiting for target after click');
}

async function expectNoJsForm(
  browser: Browser,
  baseURL: string | undefined,
  path: string,
  selector: string,
): Promise<void> {
  const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
  const noJsPage = await context.newPage();
  await noJsPage.goto(path);
  await expect(noJsPage.locator(selector)).toBeVisible();
  await context.close();
}

async function createSchedule(page: Page, name: string): Promise<string> {
  await page.goto('/schedules/add');
  await waitForHydration(page);
  await expect(page.getByRole('heading', { name: 'Schedule' })).toBeVisible();
  await page.locator('input[name="name"]').fill(name);
  await page.getByRole('button', { name: /add schedule/i }).click();
  await expect(page).toHaveURL(/\/schedules\/\d+\/items$/);
  return page.url().match(/\/schedules\/(\d+)\/items$/)?.[1] ?? '0';
}

async function createBlock(page: Page, groupName: string, blockName: string): Promise<string> {
  await page.goto('/blocks');
  await waitForHydration(page);
  await expect(page.getByRole('heading', { name: 'Block Groups' })).toBeVisible();
  await fillStable(page.getByPlaceholder('Group Name'), groupName);
  const addGroup = page.getByRole('button', { name: /add block group/i });
  await expect(addGroup).toBeEnabled();
  await addGroup.click();
  await waitForOption(page, groupName);

  await page.locator('select').first().selectOption({ label: groupName });
  await fillStable(page.getByPlaceholder('Block Name'), blockName);
  const addBlock = page.getByRole('button', { name: /add block$/i });
  await expect(addBlock).toBeEnabled();
  await addBlock.click();
  await expect(page.getByRole('link', { name: blockName })).toBeVisible();

  const href = await page.getByRole('link', { name: blockName }).first().getAttribute('href');
  expect(href).toMatch(/^\/blocks\/\d+$/);
  return href?.match(/\/blocks\/(\d+)$/)?.[1] ?? '0';
}

async function createTemplate(page: Page, groupName: string, templateName: string): Promise<string> {
  await page.goto('/templates');
  await waitForHydration(page);
  await expect(page.getByRole('heading', { name: 'Template Groups' })).toBeVisible();
  await fillStable(page.locator('#template-group-name'), groupName);
  const addGroup = page.getByRole('button', { name: /add template group/i });
  await expect(addGroup).toBeEnabled();
  await addGroup.click();
  await waitForOption(page, groupName);

  await page.locator('#template-group').selectOption({ label: groupName });
  await fillStable(page.locator('#template-name'), templateName);
  const addTemplate = page.getByRole('button', { name: /add template$/i });
  await expect(addTemplate).toBeEnabled();
  await addTemplate.click();
  await expect(page.getByRole('link', { name: templateName })).toBeVisible();

  const href = await page.getByRole('link', { name: templateName }).first().getAttribute('href');
  expect(href).toMatch(/^\/templates\/\d+$/);
  return href?.match(/\/templates\/(\d+)$/)?.[1] ?? '0';
}

async function createDeco(page: Page, groupName: string, decoName: string): Promise<string> {
  await page.goto('/decos');
  await waitForHydration(page);
  await expect(page.getByRole('heading', { name: 'Deco Groups' })).toBeVisible();
  await fillStable(page.locator('#deco-group-name'), groupName);
  const addGroup = page.getByRole('button', { name: /add deco group/i });
  await expect(addGroup).toBeEnabled();
  await addGroup.click();
  await waitForOption(page, groupName);

  await page.locator('#deco-group').selectOption({ label: groupName });
  await fillStable(page.locator('#deco-name'), decoName);
  const addDeco = page.getByRole('button', { name: /add deco$/i });
  await expect(addDeco).toBeEnabled();
  await addDeco.click();
  await expect(page.getByRole('link', { name: decoName })).toBeVisible();

  const href = await page.getByRole('link', { name: decoName }).first().getAttribute('href');
  expect(href).toMatch(/^\/decos\/\d+$/);
  return href?.match(/\/decos\/(\d+)$/)?.[1] ?? '0';
}

async function createDecoTemplate(
  page: Page,
  groupName: string,
  templateName: string,
): Promise<string> {
  await page.goto('/deco-templates');
  await waitForHydration(page);
  await expect(page.getByRole('heading', { name: 'Deco Template Groups' })).toBeVisible();
  await fillStable(page.locator('#deco-template-group-name'), groupName);
  const addGroup = page.getByRole('button', { name: /add deco template group/i });
  await expect(addGroup).toBeEnabled();
  await addGroup.click();
  await waitForOption(page, groupName);

  await page.locator('#deco-template-group').selectOption({ label: groupName });
  await fillStable(page.locator('#deco-template-name'), templateName);
  const addTemplate = page.getByRole('button', { name: /add deco template$/i });
  await expect(addTemplate).toBeEnabled();
  await addTemplate.click();
  await expect(page.getByRole('link', { name: templateName })).toBeVisible();

  const href = await page.getByRole('link', { name: templateName }).first().getAttribute('href');
  expect(href).toMatch(/^\/deco-templates\/\d+$/);
  return href?.match(/\/deco-templates\/(\d+)$/)?.[1] ?? '0';
}

test.describe('scheduling route-family parity', () => {
  test('schedules, blocks, templates, decos, and deco templates keep hydrated and fallback workflows intact', async ({
    browser,
    baseURL,
    page,
  }, testInfo) => {
    test.setTimeout(120_000);
    test.skip(
      testInfo.project.name !== 'chromium',
      'This spec mutates shared scheduling state; Chromium proof avoids cross-project data races.',
    );

    const runtimeErrors: string[] = [];
    page.on('console', (message) => {
      if (message.type() === 'error') {
        runtimeErrors.push(message.text());
      }
    });
    page.on('pageerror', (error) => runtimeErrors.push(error.message));
    await forceEnglish(page);

    const scheduleName = uniqueName('E2E Schedule');
    const scheduleId = await createSchedule(page, scheduleName);
    expect(Number(scheduleId)).toBeGreaterThan(0);
    await page.goto(`/schedules/${scheduleId}/items`);
    await expect(page.getByRole('heading', { name: 'Schedule Items' })).toBeVisible();
    await clickUntilVisible(
      page,
      page.getByRole('button', { name: /add schedule item/i }),
      page.getByText('Schedule Item Filler'),
    );
    await expect(
      page.getByText(/pre-, mid-, and post-roll filler applies to every media item/i),
    ).toBeVisible();
    await scheduleItemControl(page, 'Collection Type', 'select').selectOption('9');
    await scheduleItemControl(page, 'Search Title', 'input').fill('Primary Videos');
    await scheduleItemControl(page, 'Search Query', 'input').fill('type:music_video');
    await scheduleItemControl(page, 'Playout Mode', 'select').selectOption('3');
    await scheduleItemControl(page, 'Multiple Count', 'input').fill('3');
    const subtitleMode = scheduleItemControl(page, 'Subtitle Mode', 'select');
    await expect(subtitleMode).toHaveValue('');
    await subtitleMode.selectOption('0');
    await scheduleItemControl(page, 'Playback Order', 'select').selectOption('-1');
    await page.getByLabel('Spacing preset').selectOption('balanced');
    await expect(page.getByLabel('Videos between similar items')).toHaveValue('4');
    await expect(page.getByLabel('Minutes between similar items')).toHaveValue('30');
    await scheduleItemControl(page, 'Playback Order', 'select').selectOption('2');
    await expect(page.getByLabel('Spacing preset')).toBeHidden();
    await scheduleItemControl(page, 'Playback Order', 'select').selectOption('-1');
    await expect(page.getByLabel('Spacing preset')).toBeVisible();

    await page.getByRole('button', { name: /add schedule item/i }).click();
    await scheduleItemControl(page, 'Collection Type', 'select').selectOption('9');
    await scheduleItemControl(page, 'Search Title', 'input').fill('Bumpers');
    await expect(subtitleMode).toHaveValue('');
    await scheduleItemControl(page, 'Search Query', 'input').fill('library_id:2');
    await page.getByRole('button', { name: /save and refresh/i }).click();

    await expect(page.locator('tbody tr')).toHaveCount(2);
    await expect(page.locator('tbody tr').nth(0)).toContainText('Primary Videos');
    await expect(page.locator('tbody tr').nth(0)).toContainText('Multiple (3)');
    await expect(page.locator('tbody tr').nth(1)).toContainText('Bumpers');
    await expect(page.locator('tbody tr').nth(1)).toContainText('One');
    await page.locator('tbody tr').nth(0).click();
    await expect(scheduleItemControl(page, 'Playback Order', 'select')).toHaveValue('-1');
    await expect(page.getByLabel('Spacing preset')).toHaveValue('balanced');
    await page.screenshot({ path: screenshotPath(testInfo, 'schedule-smart-shuffle-desktop') });

    const mobileContext = await browser.newContext({ baseURL, viewport: { width: 390, height: 844 } });
    const mobilePage = await mobileContext.newPage();
    const mobileRuntimeErrors: string[] = [];
    mobilePage.on('console', (message) => {
      if (message.type() === 'error' || message.type() === 'warning') mobileRuntimeErrors.push(message.text());
    });
    mobilePage.on('pageerror', (error) => mobileRuntimeErrors.push(error.message));
    await forceEnglish(mobilePage);
    await mobilePage.goto(`/schedules/${scheduleId}/items`);
    await waitForHydration(mobilePage);
    await mobilePage.locator('tbody tr').nth(0).click();
    await expect(scheduleItemControl(mobilePage, 'Playback Order', 'select')).toHaveValue('-1');
    await expect(scheduleItemControl(mobilePage, 'Subtitle Mode', 'select')).toHaveValue('0');
    await expect(mobilePage.getByLabel('Spacing preset')).toHaveValue('balanced');
    await scheduleItemControl(mobilePage, 'Playback Order', 'select').scrollIntoViewIfNeeded();
    await mobilePage.screenshot({ path: screenshotPath(testInfo, 'schedule-smart-shuffle-mobile') });
    await expectNoRuntimeErrors(mobilePage, mobileRuntimeErrors);
    await mobileContext.close();

    await page.reload();
    await waitForHydration(page);
    await expect(page.locator('tbody tr')).toHaveCount(2);
    await expect(page.locator('tbody tr').nth(0)).toContainText('Primary Videos');
    await expect(page.locator('tbody tr').nth(1)).toContainText('Bumpers');
    const scheduleRows = page.locator('tbody tr');
    await expect(scheduleRows.last().getByTitle('Move Down')).toBeDisabled();
    await scheduleRows.first().getByTitle('Move Down').click();
    await expect(scheduleRows.first()).toContainText('Bumpers');
    await expect(scheduleRows.last()).toContainText('Primary Videos');
    await scheduleRows.last().getByTitle('Move Up').click();
    await expect(scheduleRows.first()).toContainText('Primary Videos');
    await scheduleRows.last().getByTitle('Delete Schedule Item').click();
    await expect(scheduleRows).toHaveCount(1);
    await expect(scheduleRows.first().getByTitle('Move Down')).toBeDisabled();
    await expect(page.locator('form#schedule-items-fallback-form')).toHaveCount(0);
    await expectNoJsForm(
      browser,
      baseURL,
      `/schedules/${scheduleId}/items`,
      'form#schedule-items-fallback-form',
    );

    await page.goto('/schedules');
    await expect(page.getByRole('heading', { name: 'Schedules' })).toBeVisible();
    await page.getByPlaceholder('Search for schedules').fill(scheduleName);
    await expect(page.getByRole('cell', { name: scheduleName }).first()).toBeVisible();
    await page.screenshot({ path: screenshotPath(testInfo, 'scheduling-schedules'), fullPage: true });

    const blockGroupName = uniqueName('E2E Block Group');
    const blockName = uniqueName('E2E Block');
    const blockId = await createBlock(page, blockGroupName, blockName);
    expect(Number(blockId)).toBeGreaterThan(0);
    const blockGroupId = await page.locator('select').first().inputValue();
    const inheritedBlockResponse = await page.request.post('/admin-api/blocks/items/save', {
      form: {
        block_id: blockId,
        group_id: blockGroupId,
        name: blockName,
        duration_hours: '0',
        duration_minutes: '30',
        stop_scheduling: '0',
        action: 'save',
        item_index: '0',
        item_id: '0',
        item_collection_type: '9',
        item_collection_id: '',
        item_multi_collection_id: '',
        item_smart_collection_id: '',
        item_media_item_id: '',
        item_search_title: 'Inherited Search',
        item_search_query: 'type:music_video',
        item_collection_name: 'Inherited Search',
        item_playback_order: '2',
        item_smart_shuffle_preset: 'off',
        item_smart_shuffle_scope: 'playout',
        item_smart_shuffle_after_items: '0',
        item_smart_shuffle_after_duration_minutes: '0',
        item_smart_shuffle_include_filler: 'false',
        item_smart_shuffle_rules: '',
        item_smart_shuffle_filter_rules: '',
        item_watermark_ids: '',
        item_graphics_element_ids: '',
      },
      maxRedirects: 0,
    });
    expect(inheritedBlockResponse.status()).toBe(303);

    const blockFallbackContext = await browser.newContext({ javaScriptEnabled: false, baseURL });
    const blockFallbackPage = await blockFallbackContext.newPage();
    await blockFallbackPage.goto(`/blocks/${blockId}`);
    const fallbackForm = blockFallbackPage.locator('form#block-items-fallback-form');
    await expect(fallbackForm).toBeVisible();
    await expect(
      fallbackForm.locator('input[name="item_smart_shuffle_inherited_legacy"]'),
    ).toHaveValue('true');
    await Promise.all([
      blockFallbackPage.waitForURL('/blocks'),
      blockFallbackPage.getByRole('button', { name: /save block/i }).click(),
    ]);
    await blockFallbackContext.close();

    await page.goto(`/blocks/${blockId}`);
    await waitForHydration(page);
    await expect(page.getByRole('heading', { name: 'Block', exact: true })).toBeVisible({
      timeout: 15_000,
    });
    await expect(page.getByRole('button', { name: /save block/i })).toBeVisible();
    await expect(page.getByRole('button', { name: /preview/i })).toBeVisible();
    await page.locator('tbody tr').first().click();
    await page.getByText('Smart Shuffle', { exact: true }).click();
    await expect(page.getByText(/has no Smart Shuffle override/)).toBeVisible();
    const blockSpacingPreset = page.getByLabel('Spacing preset');
    await expect(blockSpacingPreset).toBeDisabled();
    await page.getByRole('button', { name: 'Override for this Block item' }).click();
    await expect(blockSpacingPreset).toBeEnabled();
    await expect(blockSpacingPreset).toHaveValue('off');
    await page.screenshot({ path: screenshotPath(testInfo, 'scheduling-block-editor'), fullPage: true });

    // Changing the override can render a fresh, collapsed details panel.
    if (!(await blockSpacingPreset.isVisible())) {
      await page.getByText('Smart Shuffle', { exact: true }).click();
    }
    await blockSpacingPreset.selectOption('balanced');
    await expect(blockSpacingPreset).toHaveValue('balanced');
    await expect(page.getByText('Videos between similar items', { exact: true })
      .locator('..').locator('input')).toHaveValue('4');
    await expect(page.getByText('Minutes between similar items', { exact: true })
      .locator('..').locator('input')).toHaveValue('30');

    const blockRows = page.locator('tbody tr');
    await expect(blockRows).toHaveCount(1);
    await expect(blockRows.first().getByTitle('Move Down')).toBeDisabled();
    await page.getByRole('button', { name: 'Add Block Item' }).click();
    await expect(blockRows).toHaveCount(2);
    await expect(blockRows.last().getByTitle('Move Down')).toBeDisabled();
    await blockRows.first().getByTitle('Move Down').click();
    await expect(blockRows.last()).toContainText('Inherited Search');
    await blockRows.first().getByTitle('Remove').click();
    await expect(blockRows).toHaveCount(1);
    await expect(blockRows.first().getByTitle('Move Down')).toBeDisabled();

    const templateGroupName = uniqueName('E2E Template Group');
    const templateName = uniqueName('E2E Template');
    const templateId = await createTemplate(page, templateGroupName, templateName);
    expect(Number(templateId)).toBeGreaterThan(0);
    await page.goto(`/templates/${templateId}`);
    await expect(page.getByRole('heading', { name: 'General' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Add Content', exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Remove Content', exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Content', exact: true })).toBeVisible();
    await expect(page.locator('form#template-editor-form').first()).toBeVisible();
    await page.screenshot({ path: screenshotPath(testInfo, 'scheduling-template-editor'), fullPage: true });

    const decoGroupName = uniqueName('E2E Deco Group');
    const decoName = uniqueName('E2E Deco');
    const decoId = await createDeco(page, decoGroupName, decoName);
    expect(Number(decoId)).toBeGreaterThan(0);
    await page.goto(`/decos/${decoId}`);
    await expect(page.getByRole('heading', { name: 'Deco', exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Break Content', exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Default Filler', exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Dead Air Fallback', exact: true })).toBeVisible();
    await expect(page.locator('form#deco-editor-form').first()).toBeVisible();
    await page.screenshot({ path: screenshotPath(testInfo, 'scheduling-deco-editor'), fullPage: true });

    const decoTemplateGroupName = uniqueName('E2E Deco Template Group');
    const decoTemplateName = uniqueName('E2E Deco Template');
    const decoTemplateId = await createDecoTemplate(page, decoTemplateGroupName, decoTemplateName);
    expect(Number(decoTemplateId)).toBeGreaterThan(0);
    await page.goto(`/deco-templates/${decoTemplateId}`);
    await expect(page.getByRole('heading', { name: 'Deco Template', exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Decos', exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Content', exact: true })).toBeVisible();
    await expect(page.locator('form#deco-template-editor-form').last()).toBeVisible();
    await page.screenshot({
      path: screenshotPath(testInfo, 'scheduling-deco-template-editor'),
      fullPage: true,
    });

    await expectNoRuntimeErrors(page, runtimeErrors);
  });
});
