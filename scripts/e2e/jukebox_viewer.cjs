// Browser half of jukebox_viewer.py. All data belongs to its temporary host.
const assert = require("node:assert/strict");
const { DatabaseSync } = require("node:sqlite");
const { chromium, expect } = require("@playwright/test");

const addonId = "org.ersatzrs.addon.video-jukebox";
const [baseURL, publicURL, bundle, dbPath] = process.argv.slice(2);

async function hydrated(page, path) {
  assert.equal((await page.goto(path)).status(), 200);
  await page.waitForFunction(() => window.__ersatzrs_hydrated === true, undefined, { timeout: 30000 });
}

async function confirm(page, name) {
  await page.locator(`#${name}`).getByRole("button", { name: "Confirm", exact: true }).click();
}

async function install(page) {
  await hydrated(page, "/settings/addons?view=sources");
  await page.getByRole("button", { name: "Enable", exact: true }).click();
  await confirm(page, "addon-unknown-sources-dialog");
  const picker = page.getByLabel("Repository package", { exact: true });
  await expect(picker).toBeEnabled();
  await picker.setInputFiles(bundle);
  const uploadResponse = page.waitForResponse(response =>
    new URL(response.url()).pathname === "/admin-api/addons/repository-bundle");
  await page.getByRole("button", { name: "Add repository", exact: true }).click();
  const upload = await uploadResponse;
  assert.equal(upload.status(), 200, "official repository bundle accepted");
  const source = (await upload.json()).repository.id;
  await hydrated(page, `/settings/addons/${addonId}?source=${encodeURIComponent(source)}`);
  await page.getByRole("button", { name: "Install", exact: true }).click();
  await confirm(page, "addon-install-dialog");
  await page.getByRole("button", { name: "Enable", exact: true }).click();
  await confirm(page, "addon-toggle-dialog");
  await expect(page.getByRole("button", { name: "Disable", exact: true })).toBeVisible();
  console.log("The management UI accepted the repository ZIP, installed the jukebox and enabled the managed copy.");
}

async function form(page, route, fields, status) {
  const response = await page.request.post(route, {
    data: new URLSearchParams(fields).toString(),
    headers: { Origin: new URL(page.url()).origin, "Content-Type": "application/x-www-form-urlencoded" },
    maxRedirects: 0,
  });
  assert.equal(response.status(), status, `POST ${new URL(route, baseURL).pathname}`);
  return response.headers().location;
}

async function publishedCodes(page, channel) {
  assert.equal((await page.goto(`/jukebox/watch/${channel}`)).status(), 200);
  return page.locator("main li").allTextContents();
}

async function submission(page, code) {
  return {
    code,
    generation: await page.locator('input[name="generation"]').inputValue(),
    nonce: await page.locator('input[name="nonce"]').inputValue(),
  };
}

async function saveAdminForm(page, editor) {
  const action = await editor.getAttribute("action");
  const response = page.waitForResponse(reply =>
    reply.request().method() === "POST" && new URL(reply.url()).pathname === action);
  await editor.getByRole("button", { name: /save|assign/i }).first().click();
  assert.equal((await response).status(), 303, action);
}

async function verifyBlockPicker(browser, admin, db) {
  const block = "/blocks/10";
  const fallback = await browser.newContext({ baseURL, javaScriptEnabled: false, locale: "en-US" });
  try {
    const page = await fallback.newPage();
    assert.equal((await page.goto(block)).status(), 200);
    const group = page.locator('select[name="item_collection_id"] optgroup[label="Jukebox collections"]');
    assert.deepEqual(await group.locator("option").allTextContents(), ["Evening requests", "Requests"]);
  } finally {
    await fallback.close();
  }
  for (const id of [20, 10]) {
    await hydrated(admin, block);
    await admin.locator("main table").first().locator("tbody tr").first().click();
    await admin.getByLabel("Collection Type", { exact: true }).selectOption(`jukebox:${id}`);
    await admin.getByRole("button", { name: "Save Block", exact: true }).click();
    await expect(admin).toHaveURL(/\/blocks$/);
    const saved = db.prepare("SELECT CollectionId FROM BlockItem WHERE BlockId=10").get();
    assert.equal(saved.CollectionId, id);
  }
  console.log("The no-JS Block picker offered both published editions. The hydrated editor saved both collection choices.");
}

async function verifyViewer(browser, admin) {
  const db = new DatabaseSync(dbPath);
  const publish = "/admin-api/collections/jukebox/publish";
  const edition = { collection_id: "10", addon_id: addonId };
  const path = "/jukebox/watch/1";
  // The host can serve the viewer on a different listener from the admin.
  const owner = await browser.newContext({ baseURL: publicURL, javaScriptEnabled: false });
  const stranger = await browser.newContext({ baseURL: publicURL, javaScriptEnabled: false });
  try {
    const first = await owner.newPage();
    const second = await stranger.newPage();
    assert.equal((await first.request.post(publish, { form: edition })).status(), 404);
    await form(admin, publish, edition, 303);
    await form(admin, publish, { ...edition, collection_id: "20" }, 303);
    await verifyBlockPicker(browser, admin, db);
    for (const channel of [1, 2]) {
      assert.equal((await first.request.get(`/jukebox/watch/${channel}`)).status(), 404);
    }
    for (const channel of [1, 2]) {
      await form(admin, `/admin-api/channels/${channel}/jukebox/save`, { collection_id: "10" }, 303);
    }
    assert.equal((await admin.goto("/channels/1/jukebox")).status(), 200);
    await expect(admin.locator(`a[href="${new URL(path, publicURL).href}"]`)).toBeVisible();
    assert.equal((await admin.goto("/collections/jukebox?collection_id=10")).status(), 200);
    await expect(admin.locator('form[action="/admin-api/collections/jukebox/publish"]')).toBeVisible();
    const before = await publishedCodes(first, 1);
    assert.deepEqual(before, ["001 Request clip"]);
    assert.deepEqual(await publishedCodes(second, 2), before);
    // The Rust scheduling test verifies real materialization. Place one occurrence
    // at the browser's wall clock to exercise the viewer boundary without sleeping.
    const morningForm = await submission(first, "001");
    const occurrence = db.prepare(`INSERT INTO PlayoutItem
      (PlayoutId,MediaItemId,Start,Finish,InPoint,OutPoint,GuideGroup,FillerKind,DisableWatermarks,CollectionKey)
      VALUES (10,12,datetime('now','-1 minute'),datetime('now','+1 minute'),'00:00:00','00:00:12',0,0,0,?)`)
      .run(JSON.stringify({ CollectionType: 0, CollectionId: 20 }));
    try {
      assert.deepEqual(await publishedCodes(first, 1), ["001 Second clip"]);
      assert.deepEqual(await publishedCodes(second, 2), before);
      await form(first, path, morningForm, 409);
      const location = await form(first, path, await submission(first, "001"), 303);
      const requestId = new URL(location, publicURL).searchParams.get("request");
      const eveningRequest = db.prepare("SELECT MediaItemId, JukeboxCollectionId FROM JukeboxRequest WHERE Id=?").get(requestId);
      assert.equal(eveningRequest.MediaItemId, 12);
      assert.equal(eveningRequest.JukeboxCollectionId, 20);
      console.log("The active block changed code 001 to the evening video on channel 1. Its earlier form was refused.");
    } finally {
      db.prepare("DELETE FROM PlayoutItem WHERE Id=?").run(occurrence.lastInsertRowid);
    }
    assert.deepEqual(await publishedCodes(first, 1), before);
    const stale = await submission(first, "001");
    assert.ok(stale.generation && stale.nonce, "viewer form carries edition and submission nonce");
    const range = admin.locator('#code-ranges form[action$="/island/save"]').last();
    await range.locator('[name="name"]').fill("Singles");
    await range.locator('[name="first"]').fill("2");
    await range.locator('[name="last"]').fill("4");
    await saveAdminForm(admin, range);
    db.prepare("INSERT INTO CollectionItem (CollectionId,MediaItemId) VALUES (10,12)").run();
    await form(admin, publish, edition, 303);
    await form(first, path, stale, 409);
    const refreshed = await publishedCodes(first, 1);
    assert.deepEqual(refreshed, ["001 Request clip", "005 Second clip"]);
    assert.deepEqual(await publishedCodes(second, 2), refreshed);
    assert.equal(db.prepare("SELECT COUNT(*) AS n FROM JukeboxRequest WHERE JukeboxCollectionId=10").get().n, 0);
    console.log("Both channels retained 001, skipped reserved 002–004 and gained 005. The host refused the stale edition.");

    await admin.goto("/collections/jukebox?collection_id=10");
    await admin.locator('a[href*="clip=12#edit-clip"]').click();
    const single = admin.locator("#edit-clip");
    await single.locator('[name="start"]').fill("2");
    await saveAdminForm(admin, single);
    assert.deepEqual(await publishedCodes(first, 1), ["001 Request clip", "002 Second clip"]);
    for (const [destination, expected] of [
      ["1", ["001 Second clip", "002 Request clip"]],
      ["2", ["001 Request clip", "002 Second clip"]],
    ]) {
      await admin.locator('a[href*="clip=12#edit-clip"]').click();
      await single.locator('[name="start"]').fill(destination);
      await single.getByLabel("Swap with the clip using that code", { exact: true }).check();
      await saveAdminForm(admin, single);
      assert.deepEqual(await publishedCodes(first, 1), expected);
      assert.deepEqual(await publishedCodes(second, 2), expected);
    }
    console.log("The occupied-code control swapped both clips on both channels and reversed the swap.");
    await admin.locator('#clip-codes a[href*="select=all"]').click();
    const bulk = admin.locator('#clip-codes form[action$="/renumber"]').last();
    assert.equal(await bulk.locator('[name="media_id"]:checked').count(), 2);
    await bulk.locator('[name="start"]').fill("3");
    await saveAdminForm(admin, bulk);
    assert.deepEqual(db.prepare("SELECT MediaItemId FROM CollectionItem WHERE CollectionId=10 ORDER BY MediaItemId").all().map(row => row.MediaItemId), [11, 12]);
    const after = await publishedCodes(first, 1);
    assert.deepEqual(after, ["003 Request clip", "004 Second clip"]);
    await form(admin, publish, edition, 303);
    assert.deepEqual(await publishedCodes(first, 1), after);
    assert.deepEqual(await publishedCodes(second, 2), after);
    console.log("Single and bulk placement populated reserved pockets; both published channel views retained those codes after refresh.");

    const fresh = await submission(first, "003");
    await form(second, path, fresh, 400); // A channel-2 cookie cannot submit on channel 1.
    await first.locator('input[name="code"]').fill("003");
    await first.getByRole("button", { name: "Request video" }).click();
    await expect(first).toHaveURL(/[?]request=\d+$/);
    const receiptUrl = new URL(first.url());
    const id = receiptUrl.searchParams.get("request");
    await expect(first.locator("main")).toContainText(`Request ${id} · Pending`);
    const replay = await form(first, path, fresh, 303);
    assert.equal(new URL(replay, baseURL).search, receiptUrl.search);
    assert.equal(db.prepare("SELECT COUNT(*) AS n FROM JukeboxRequest WHERE JukeboxCollectionId=10").get().n, 1);
    await publishedCodes(second, 1); // Issue a separate valid channel-1 viewer cookie.
    assert.equal((await second.request.get(receiptUrl.href)).status(), 404);
    await form(admin, "/admin-api/channels/1/jukebox/moderate", { request_id: id, decision: "approve" }, 303);
    await first.reload();
    await expect(first.locator("#receipt + p")).toHaveText(new RegExp(`Request ${id} · (Accepted|Queued)`));
    await form(admin, "/admin-api/channels/1/jukebox/disable", {}, 303);
    assert.equal((await first.request.get(path)).status(), 404);
    assert.equal((await first.request.get(receiptUrl.href)).status(), 404);
    assert.deepEqual(await publishedCodes(second, 2), after);
    console.log("A viewer submitted without JavaScript, retried once and read their moderated receipt. A different session could not read it. Disabling one channel preserved the other.");
  } finally {
    await owner.close();
    await stranger.close();
    db.close();
  }
}

async function run() {
  const browser = await chromium.launch();
  try {
    const admin = await browser.newPage({ baseURL, locale: "en-US" });
    await admin.goto("/healthz");
    await form(admin, "/admin-api/settings/ui/save", { language: "en-us", is_dark_mode: "true" }, 303);
    await install(admin);
    await verifyViewer(browser, admin);
  } finally {
    await browser.close();
  }
}

if (require.main === module) {
  run().catch(error => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
