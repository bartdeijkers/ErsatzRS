import { expect, test, type Locator } from '@playwright/test';
import { seedMetadataEditor, sqlite } from './fixtures/addon-metadata';
import { waitForHydration } from './hydration';

test('filtered item survives validation, publication, Back and reload', async ({ page }, info) => {
  test.skip(!process.env.E2E_DB_PATH, 'Requires the isolated browser test database.');
  test.setTimeout(120_000);
  const { listId, firstItemId, secondItemId } = seedMetadataEditor(info);
  // The legacy editor fixture defaults to manual publication. Use the same
  // automatic policy as a list saved in Settings, with two playable items.
  sqlite(`
    UPDATE "AddonMediaListItem" SET "Availability" = 0 WHERE "Id" = ${secondItemId};
    UPDATE "AddonMediaList" SET "RefreshPublicationPolicy" = 2 WHERE "Id" = ${listId};
  `);
  await page.request.post('/admin-api/settings/ui/save', {
    form: { language: 'en-us', is_dark_mode: 'true' }, maxRedirects: 0,
  });
  const list = `/media/addon-lists/${listId}`;
  const detail = `${list}/items/${firstItemId}`;
  const active = page.locator('[data-nav-drawer] a[aria-current="page"]');
  const draftRevision = () => Number(sqlite(`SELECT "DraftRevision" FROM "AddonMediaList" WHERE "Id" = ${listId};`));
  const submit = async (control: Locator) => {
    await Promise.all([
      page.waitForEvent('framenavigated', frame => frame === page.mainFrame()),
      control.click(),
    ]);
    await waitForHydration(page);
  };

  await page.goto(list);
  await waitForHydration(page);
  await expect(active).toHaveAttribute('href', '/media/addon-lists');
  await expect(active).toHaveCSS('box-shadow', 'none');
  await expect(active).toHaveCSS('border-left-width', '0px');
  await expect(active).toHaveCSS('background-color', 'rgb(27, 51, 32)');
  await expect(active).toHaveCSS('color', 'rgb(98, 223, 125)');
  const initialRevision = draftRevision();
  const query = page.getByRole('searchbox', { name: 'Search items', exact: true });
  const status = page.locator('#workspace-category');
  await expect(status).toHaveAccessibleName('Status');
  await expect(page.getByRole('button', { name: 'Sync now', exact: true })).toHaveAttribute('value', 'reconcile');
  await query.fill('Primary');
  // The new Sync action must never become the implicit submitter.
  const submitted = page.waitForRequest(r => r.method() === 'POST' && new URL(r.url()).pathname === list);
  await Promise.all([page.waitForEvent('framenavigated', frame => frame === page.mainFrame()), query.press('Enter')]);
  expect(new URLSearchParams((await submitted).postData() ?? '').get('intent')).toBe('filter');
  await waitForHydration(page);
  await expect(query).toHaveValue('Primary');
  await Promise.all([
    page.waitForEvent('framenavigated', frame => frame === page.mainFrame()),
    status.selectOption('included'),
  ]);
  await waitForHydration(page);
  await expect(status).toHaveValue('included');
  await submit(page.locator('button[name="intent"][value="filter"]'));
  const item = page.locator(`#item-${firstItemId}`);
  const selected = item.getByRole('checkbox', { name: /^Selected for editing:/ });
  await expect(page.locator('.episode-row')).toHaveCount(1);
  await selected.check();
  await submit(item.locator(`button[formaction="${detail}"]`));
  await expect(page).toHaveURL(detail);
  await expect(active).toHaveAttribute('href', '/media/addon-lists');

  const title = page.locator('[name="metadata_title"]');
  const changed = 'Primary episode edited';
  const save = page.locator('.item-navigation [data-save-indicator]');
  await title.fill(changed);
  await page.locator('[name="numbering_mode"][value="numbered"]').check();
  await page.locator('[name="season"]').fill('2');
  await submit(save);
  await expect(page.locator('#workspace-errors')).toBeVisible();
  await expect(page.locator('#workspace-errors a[href="#workspace-season"]')).toHaveText('Season');
  await expect(page.locator('#workspace-errors a[href="#workspace-episode"]')).toHaveText('Episode');
  await expect(title).toHaveValue(changed);
  await expect(page.locator('[name="season"]')).toHaveValue('2');
  expect(draftRevision()).toBe(initialRevision);
  expect(sqlite(`SELECT "MetadataOverrideJson" FROM "AddonMediaListItem" WHERE "Id" = ${firstItemId};`)).toBe('{}');

  await page.locator('[name="episode"]').fill('1');
  await submit(save);
  await expect(page.locator('#workspace-errors')).toHaveCount(0);
  const savedRevision = draftRevision();
  expect(savedRevision).toBe(initialRevision + 1);
  await submit(page.locator(`.tab-link[formaction="${list}"]`));
  await expect(page.locator('#workspace-query')).toHaveValue('Primary');
  await expect(selected).toBeChecked();
  await expect(page.locator(`#item-${secondItemId}`)).toHaveCount(0);

  // Match this exact draft, even if the worker already published the seed.
  // Remote streams retain editorial overrides in the revision metadata.
  const published = () => sqlite(`
    SELECT r."Revision" FROM "AddonMediaList" l
    JOIN "AddonMediaListRevision" r ON r."AddonMediaListId" = l."Id" AND r."Revision" = l."PublishedRevision"
    JOIN "AddonMediaListRevisionItem" i ON i."AddonMediaListRevisionId" = r."Id"
    JOIN "AddonMediaListItem" a ON a."AddonMediaListId" = l."Id" AND a."ProviderId" = i."ProviderId"
    WHERE l."Id" = ${listId} AND l."ReviewState" = 2 AND l."PublicationJournalJson" IS NULL
      AND r."SourceDraftRevision" = ${savedRevision} AND a."Id" = ${firstItemId}
      AND i."Included" = 1 AND i."Published" = 1
      AND json_extract(i."MetadataJson", '$.title') = '${changed}'
      AND json_extract(i."MetadataJson", '$.season') = 2
      AND json_extract(i."MetadataJson", '$.episode') = 1;`);
  await expect.poll(published, { timeout: 60_000 }).toMatch(/^[1-9]\d*$/);
  const revision = published();

  // Exercise history on fresh GETs so Back cannot resubmit a save.
  await page.goto(list);
  await waitForHydration(page);
  await page.goto(detail);
  await waitForHydration(page);
  await expect(title).toHaveValue(changed);
  await page.goBack();
  await expect(page).toHaveURL(list);
  await page.reload();
  await waitForHydration(page);
  await submit(item.locator(`button[formaction="${detail}"]`));
  await expect(title).toHaveValue(changed);
  await expect(page.locator('[name="season"]')).toHaveValue('2');
  await expect(page.locator('[name="episode"]')).toHaveValue('1');
  expect(draftRevision()).toBe(savedRevision);
  expect(published()).toBe(revision);
});
