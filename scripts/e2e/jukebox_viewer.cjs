// Browser half of jukebox_viewer.py. All data belongs to its temporary host.
const assert = require("node:assert/strict");
const { DatabaseSync } = require("node:sqlite");
const { chromium, expect } = require("@playwright/test");
const { verifyCooldowns } = require("./jukebox_cooldowns.cjs");
const { verifyGrid } = require("./jukebox_grid.cjs");

const addonId = "org.ersatzrs.addon.video-jukebox";
const teletextAddonId = "org.ersatzrs.addon.jukebox-teletext";
const guideAddonId = "org.ersatzrs.addon.tvguide-teletext";
const [baseURL, publicURL, bundle, dbPath] = process.argv.slice(2);

async function hydrated(page, path) {
  if (path) assert.equal((await page.goto(path)).status(), 200);
  await page.waitForFunction(() => window.__ersatzrs_hydrated === true, undefined, { timeout: 30000 })
    .catch(error => { throw new Error(`Hydration failed on ${path}: ${error.message}`); });
}

async function confirm(page, name) {
  // Both actions reload the page. The next button is visible in the server
  // response before its click handler has attached.
  await Promise.all([
    page.waitForEvent("framenavigated", { predicate: frame => frame === page.mainFrame(), timeout: 30000 }),
    page.locator(`#${name}`).getByRole("button", { name: "Confirm", exact: true }).click(),
  ]);
  await hydrated(page);
}

async function install(page) {
  await hydrated(page, "/settings/addons?view=sources");
  const official = page.locator("#official-source");
  const remove = official.getByRole("link", { name: "Remove source", exact: true });
  if (await remove.isVisible()) {
    await remove.click();
    await official.getByRole("button", { name: "Remove source", exact: true }).click();
  }
  await page.getByTestId("allow-unknown-sources").click();
  await page.getByTestId("confirm-unknown-sources").click();
  const picker = page.locator("#install-from-file");
  await picker.locator("input[type=file]").setInputFiles(bundle);
  await picker.getByRole("button", { name: "Review file", exact: true }).click();
  await page.locator('#addon-file-review form[action$="/confirm"] button').click();
  await expect(picker.locator('a[href*="view=browse"]')).toBeVisible();
  const source = "org.ersatzrs.repository.official";
  for (const id of [addonId, teletextAddonId]) {
    await hydrated(page, `/settings/addons/${id}?source=${encodeURIComponent(source)}`);
    await page.getByRole("button", { name: "Install", exact: true }).click();
    await confirm(page, "addon-install-dialog");
    await page.getByRole("button", { name: "Enable", exact: true }).click();
    await confirm(page, "addon-toggle-dialog");
    await expect(page.getByRole("button", { name: "Disable", exact: true })).toBeVisible();
  }
  console.log("The management UI accepted the repository ZIP and enabled both installed jukebox add-ons.");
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
  return page.locator("#codes .jb-entry").evaluateAll(rows => rows.map(row =>
    row.querySelector(".jb-entry-code").textContent + " " + row.querySelector(".jb-entry-title").textContent
  ));
}

async function submission(page, code) {
  await page.locator("#jb-code").fill(code);
  await page.getByRole("button", { name: "Continue", exact: true }).click();
  await expect(page.locator(".jb-confirm-code")).toHaveText(code);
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
  await editor.getByRole("button", { name: /save|assign|rearrange occupied codes/i }).first().click();
  assert.equal((await response).status(), 303, action);
}

function teletextResponse(page, action) {
  return page.waitForResponse(reply =>
    reply.request().method() === "POST" && new URL(reply.url()).pathname === action,
    { timeout: 45000 });
}

async function enableJukeboxTeletext(page, db) {
  assert.equal(db.prepare("SELECT 1 FROM AddonInstallation WHERE AddonId=?").get(guideAddonId), undefined);
  await hydrated(page, "/channels/1/teletext?tab=sources");
  const source = page.locator(`[data-addon-id="${teletextAddonId}"]`);
  await source.getByRole("button", { name: "Turn on for this channel", exact: true }).click();
  await expect(page).toHaveURL(/saved=binding$/);
  const binding = db.prepare("SELECT ProfileId FROM ChannelTeletextBinding WHERE ChannelId=1 AND AddonId=? AND Enabled=1");
  assert.ok(binding.get(teletextAddonId)?.ProfileId, "the channel enabled its default jukebox profile");
  const [preview] = await Promise.all([
    teletextResponse(page, "/admin-api/teletext/atlas/picture"),
    hydrated(page, "/channels/1/teletext"),
  ]);
  if (!preview.ok()) assert.fail(`Atlas preview returned ${preview.status()}: ${await preview.text()}`);
  assert.equal((await preview.json()).owner.page, 300);
  const atlas = page.locator("[data-atlas]");
  await expect(atlas).toHaveAttribute("data-ready", "true");
  await expect(atlas.locator("#atlas-number")).toHaveValue("300");
  await expect(atlas.locator("[data-image]")).toBeVisible({ timeout: 45000 });
  await expect(atlas.locator("[data-image]")).toHaveAttribute("src", /^data:image\//);
  assert.equal(db.prepare("SELECT GenerationId FROM TeletextAcceptedGenerationCurrent WHERE ChannelId=1").get(), undefined);
}

async function saveTeletextEdition(page, db, catalogGeneration) {
  const atlas = page.locator("[data-atlas]");
  await expect(atlas).toHaveAttribute("data-ready", "true");
  await expect(atlas.locator('input[name="layout"]')).toHaveValue("[]");
  const [response] = await Promise.all([
    teletextResponse(page, "/admin-api/teletext/atlas/save"),
    atlas.getByRole("button", { name: "Save teletext", exact: true }).click(),
  ]);
  assert.equal(response.status(), 303);
  const location = new URL(response.headers().location, baseURL);
  const edition = location.searchParams.get("edition");
  assert.match(edition ?? "", /^[1-9]\d*$/, location.href);
  await expect(page).toHaveURL(location.href);
  await expect(atlas.locator("[data-status]")).toHaveText(`Published · ${edition}`);
  const accepted = db.prepare(`SELECT current.GenerationId, revision.Document
    FROM TeletextAcceptedGenerationCurrent AS current
    JOIN TeletextAcceptedGeneration AS generation ON generation.Id=current.GenerationId
    JOIN TeletextPublicationRequest AS request ON request.Id=generation.RequestId
    JOIN TeletextDesignRevision AS revision ON revision.DesignId=request.DesignId AND revision.Revision=request.Revision
    WHERE current.ChannelId=1`).get();
  assert.equal(accepted?.GenerationId, Number(edition));
  const document = JSON.parse(Buffer.from(accepted.Document).toString("utf8"));
  assert.equal(document.entry_addon_id, teletextAddonId);
  assert.deepEqual(document.guide_source.channel_ids, []);
  assert.equal(document.guide_source.jukebox.channel_id, 1);
  assert.equal(document.guide_source.jukebox.generation, catalogGeneration);
  return edition;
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

async function verifyArtistRepertoire(admin, viewer, db) {
  // Artist detail requires a metadata record. Add the title after the existing
  // daypart trials, whose catalogue intentionally has an unnamed artist.
  db.prepare("INSERT INTO ArtistMetadata (ArtistId,Title,DateAdded,DateUpdated,MetadataKind) VALUES (10,'Fixture artist','2026-01-01','2026-01-01',0)").run();
  await admin.goto("/collections/jukebox");
  await admin.locator("summary").filter({ hasText: "Add Collection" }).click();
  const create = admin.locator('form[action="/admin-api/collections/jukebox/create"]');
  await create.getByRole("textbox").fill("Artist requests");
  await create.getByRole("button").click();
  await expect(admin).toHaveURL(/\/media\/collections\/\d+$/);
  const id = Number(new URL(admin.url()).pathname.split("/").pop());
  const members = db.prepare("SELECT MediaItemId FROM CollectionItem WHERE CollectionId=? ORDER BY MediaItemId");

  for (let attempt = 0; attempt < 2; attempt++) {
    await hydrated(admin, "/media/music/artists/10");
    await admin.getByRole("button", { name: "Add To Collection", exact: true }).first().click();
    const dialog = admin.getByRole("dialog").filter({ visible: true });
    await dialog.locator("select").selectOption(String(id));
    await dialog.getByRole("button", { name: "Add To Collection", exact: true }).click();
    await expect(dialog).toHaveCount(0);
    // The modal closes before the write. Its success toast identifies the saved target.
    await expect(admin.locator(`a[href="/media/collections/${id}"]`)).toBeVisible();
    assert.deepEqual(members.all(id).map(row => row.MediaItemId), [11, 12]);
  }
  assert.equal(db.prepare("SELECT COUNT(*) AS n FROM JukeboxEdition WHERE CollectionId=?").get(id).n, 0);
  await form(admin, "/admin-api/collections/jukebox/publish", { collection_id: String(id), addon_id: addonId }, 303);
  await form(admin, "/admin-api/channels/2/jukebox/save", { collection_id: String(id) }, 303);
  const codes = await publishedCodes(viewer, 2);
  assert.equal(codes.length, 2);
  assert.ok(codes.some(line => line.includes("Request")));
  assert.ok(codes.some(line => line.includes("Second")));
  assert.equal(new Set(codes.map(line => line.slice(0, 3))).size, 2);
  console.log("Created a repertoire, added the artist twice before publication and verified a unique public code for each clip.");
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
    await verifyCooldowns(browser, admin, db, baseURL, hydrated);
    await verifyBlockPicker(browser, admin, db);
    for (const channel of [1, 2]) {
      assert.equal((await first.request.get(`/jukebox/watch/${channel}`)).status(), 404);
    }
    for (const channel of [1, 2]) {
      await form(admin, `/admin-api/channels/${channel}/jukebox/save`, { collection_id: "10" }, 303);
    }
    assert.equal((await admin.goto("/channels/1/jukebox")).status(), 200);
    await expect(admin.locator(`a[href="${new URL(path, publicURL).href}"]`)).toBeVisible();
    const before = await publishedCodes(first, 1);
    assert.deepEqual(before, ["001 Request"]);
    assert.deepEqual(await publishedCodes(second, 2), before);
    const morningForm = await submission(first, "001");
    await enableJukeboxTeletext(admin, db);
    const firstTeletextEdition = await saveTeletextEdition(admin, db, morningForm.generation);
    console.log("Atlas previewed page 300 and saved the standalone jukebox edition without TV Guide installed.");
    // The Rust scheduling test verifies real materialization. Place one occurrence
    // at the browser's wall clock to exercise the viewer boundary without sleeping.
    const occurrence = db.prepare(`INSERT INTO PlayoutItem
      (PlayoutId,MediaItemId,Start,Finish,InPoint,OutPoint,GuideGroup,FillerKind,DisableWatermarks,CollectionKey)
      VALUES (10,12,datetime('now','-1 minute'),datetime('now','+1 minute'),'00:00:00','00:00:12',0,0,0,?)`)
      .run(JSON.stringify({ CollectionType: 0, CollectionId: 20 }));
    try {
      assert.deepEqual(await publishedCodes(first, 1), ["001 Second"]);
      assert.deepEqual(await publishedCodes(second, 2), before);
      const eveningForm = await submission(first, "001");
      await hydrated(admin, "/channels/1/teletext");
      assert.notEqual(await saveTeletextEdition(admin, db, eveningForm.generation), firstTeletextEdition);
      await form(first, path, morningForm, 409);
      const location = await form(first, path, eveningForm, 303);
      const requestId = new URL(location, publicURL).searchParams.get("request");
      const eveningRequest = db.prepare("SELECT MediaItemId, JukeboxCollectionId FROM JukeboxRequest WHERE Id=?").get(requestId);
      assert.equal(eveningRequest.MediaItemId, 12);
      assert.equal(eveningRequest.JukeboxCollectionId, 20);
      console.log("The active block selected the evening edition for both the viewer and teletext. Its earlier form was refused.");
    } finally {
      db.prepare("DELETE FROM PlayoutItem WHERE Id=?").run(occurrence.lastInsertRowid);
    }
    assert.deepEqual(await publishedCodes(first, 1), before);
    const stale = await submission(first, "001");
    assert.ok(stale.generation && stale.nonce, "viewer form carries edition and submission nonce");
    assert.equal((await admin.goto("/collections/jukebox?collection_id=10&tab=content")).status(), 200);
    await expect(admin.locator('form[action="/admin-api/collections/jukebox/publish"]')).toBeVisible();
    await hydrated(admin, "/collections/jukebox?collection_id=10");
    await admin.locator("#code-ranges > summary").click();
    const range = admin.locator('#code-ranges form[action$="/island/save"]').last();
    await range.locator('[name="name"]').fill("Singles");
    await range.locator('[name="first"]').fill("2");
    await range.locator('[name="last"]').fill("4");
    await saveAdminForm(admin, range);
    const addSecond = async () => {
      await admin.locator('a[href$="&tab=content"]').click();
      await admin.locator(".jb-publication details > summary").click();
      await admin.locator(".jb-search input[type=search]").fill("Second");
      await admin.locator(".jb-search button").click();
      await admin.locator('.jb-member button[value="add"]').click();
      await expect(admin.locator('.jb-member button[value="remove"]')).toBeVisible();
    };
    await addSecond();
    await admin.locator('.jb-member button[value="remove"]').click();
    await expect(admin.locator('.jb-member button[value="remove"]')).toHaveCount(0);
    await addSecond();
    assert.deepEqual(await publishedCodes(second, 2), before);
    await form(admin, publish, edition, 303);
    await form(first, path, stale, 409);
    const refreshed = await publishedCodes(first, 1);
    assert.deepEqual(refreshed, ["001 Request", "005 Second"]);
    assert.deepEqual(await publishedCodes(second, 2), refreshed);
    assert.equal(db.prepare("SELECT COUNT(*) AS n FROM JukeboxRequest WHERE JukeboxCollectionId=10").get().n, 0);
    console.log("Both channels retained 001, skipped reserved 002–004 and gained 005. The host refused the stale edition.");

    await admin.goto("/collections/jukebox?collection_id=10");
    await admin.locator('.jb-grid a[href*="clip=12#edit-clip"]').click();
    const single = admin.locator("#edit-clip");
    await single.locator('[name="start"]').fill("2");
    await saveAdminForm(admin, single);
    assert.deepEqual(await publishedCodes(first, 1), ["001 Request", "002 Second"]);
    for (const [destination, expected] of [
      ["1", ["001 Second", "002 Request"]],
      ["2", ["001 Request", "002 Second"]],
    ]) {
      await admin.locator('.jb-grid a[href*="clip=12#edit-clip"]').click();
      await single.locator('[name="start"]').fill(destination);
      await single.getByLabel("Swap with the clip using that code", { exact: true }).check();
      await saveAdminForm(admin, single);
      assert.deepEqual(await publishedCodes(first, 1), expected);
      assert.deepEqual(await publishedCodes(second, 2), expected);
    }
    console.log("The occupied-code control swapped both clips on both channels and reversed the swap.");
    // A pasted mapping is one edit of the shared edition. Invalid destinations
    // must not change even the first row or invalidate the current generation.
    const moves = admin.locator('form:has(#clip-code-moves)');
    const generation = await moves.locator('[name="generation"]').inputValue();
    for (const [mapping, expected, rejected] of [
      ["001 002\n002 002", ["001 Request", "002 Second"], true],
      ["001\t002\n002\t001", ["001 Second", "002 Request"]],
      ["002 001\n001 002", ["001 Request", "002 Second"]],
    ]) {
      await admin.locator('#jb-paste summary').click();
      await moves.locator("textarea").fill(mapping);
      await saveAdminForm(admin, moves);
      if (rejected) {
        await expect(admin.getByText(/No codes changed/)).toBeVisible();
        await expect(moves.locator('[name="generation"]')).toHaveValue(generation);
      }
      assert.deepEqual(await publishedCodes(first, 1), expected);
      assert.deepEqual(await publishedCodes(second, 2), expected);
    }
    const fallback = await browser.newPage({ baseURL, javaScriptEnabled: false });
    await fallback.goto("/collections/jukebox?collection_id=10");
    await fallback.locator('#clip-codes a[href*="select=all"]').click();
    const bulk = fallback.locator('#clip-codes form[action$="/renumber"]').last();
    assert.equal(await bulk.locator('[name="media_id"]:checked').count(), 2);
    await bulk.locator('[name="start"]').fill("3");
    await saveAdminForm(fallback, bulk);
    await fallback.close();
    assert.deepEqual(db.prepare("SELECT MediaItemId FROM CollectionItem WHERE CollectionId=10 ORDER BY MediaItemId").all().map(row => row.MediaItemId), [11, 12]);
    const after = await publishedCodes(first, 1);
    assert.deepEqual(after, ["003 Request", "004 Second"]);
    await form(admin, publish, edition, 303);
    assert.deepEqual(await publishedCodes(first, 1), after);
    assert.deepEqual(await publishedCodes(second, 2), after);
    console.log("Single and bulk placement populated reserved pockets; both published channel views retained those codes after refresh.");

    const fresh = await submission(first, "003");
    assert.notEqual(fresh.generation, morningForm.generation);
    await hydrated(admin, "/channels/1/teletext");
    assert.notEqual(await saveTeletextEdition(admin, db, fresh.generation), firstTeletextEdition);
    console.log("Saving the empty Atlas layout again accepted a new teletext edition with the latest jukebox catalog.");
    await form(second, path, fresh, 400); // A channel-2 cookie cannot submit on channel 1.
    await expect(first.locator(".jb-confirm-title")).toHaveText("Request");
    await first.getByRole("button", { name: "Yes, request it" }).click();
    await expect(first).toHaveURL(/[?]request=\d+$/);
    const receiptUrl = new URL(first.url());
    const id = receiptUrl.searchParams.get("request");
    await expect(first.locator(".jb-status")).toHaveAttribute("data-state", "pending");
    await expect(first.locator(".jb-status-title")).toHaveText("Request");
    await expect(first.locator(".jb-status [aria-current=step]")).toContainText("Received");
    const replay = await form(first, path, fresh, 303);
    assert.equal(new URL(replay, baseURL).search, receiptUrl.search);
    assert.equal(db.prepare("SELECT COUNT(*) AS n FROM JukeboxRequest WHERE JukeboxCollectionId=10").get().n, 1);
    await publishedCodes(second, 1); // Issue a separate valid channel-1 viewer cookie.
    assert.equal((await second.request.get(receiptUrl.href)).status(), 404);
    await form(admin, "/admin-api/channels/1/jukebox/moderate", { request_id: id, decision: "approve" }, 303);
    await first.reload();
    await expect(first.locator(".jb-status")).toHaveAttribute("data-state", /^(accepted|queued)$/);
    await expect(first.locator(".jb-status [aria-current=step]")).toContainText("In the queue");
    await form(admin, "/admin-api/channels/1/jukebox/disable", {}, 303);
    assert.equal((await first.request.get(path)).status(), 404);
    assert.equal((await first.request.get(receiptUrl.href)).status(), 404);
    assert.deepEqual(await publishedCodes(second, 2), after);
    console.log("A viewer submitted without JavaScript, retried once and read their moderated receipt. A different session could not read it. Disabling one channel preserved the other.");
    await verifyArtistRepertoire(admin, second, db);
    await verifyGrid(admin, db);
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
