// Real management pages. Keep the two existing viewer editions published throughout.
const assert = require("node:assert/strict");
const { expect } = require("@playwright/test");

const morning = "/collections/jukebox?collection_id=10";
const evening = "/collections/jukebox?collection_id=20";
const addonId = "org.ersatzrs.addon.video-jukebox";
const settingKey = { video: "VIDEO_COOLDOWN_MINUTES", artist: "ARTIST_COOLDOWN_MINUTES" };

async function setDefault(page, kind, minutes, valid = true) {
  const selector = `#addon-setting-${settingKey[kind]}`;
  const input = page.locator(selector);
  const row = page.getByTestId("addon-setting-row").filter({ has: input });
  await expect(input).toHaveAccessibleName(new RegExp(`Same ${kind} \\(minutes\\)`));
  await input.fill(minutes);
  const saveButton = row.getByRole("button", { name: "Save", exact: true });
  if (valid) {
    await saveButton.click();
    await expect(row.getByRole("status")).toHaveText("Saved.");
  } else {
    const posted = [];
    const record = request => {
      if (request.method() === "POST" && new URL(request.url()).pathname.startsWith("/admin-api/")) {
        posted.push(request.url());
      }
    };
    page.on("request", record);
    try {
      await saveButton.click();
      await expect(row.getByRole("status")).toHaveText("Enter whole minutes from 0 to 2147483647.");
      assert.deepEqual(posted, [], "the add-on editor rejected the invalid value before dispatch");
    } finally {
      page.off("request", record);
    }
  }
  await expect(page.getByRole("button", { name: "Disable", exact: true })).toBeVisible();
}

function interval(form, kind) {
  return form.getByLabel(`Same ${kind} (minutes)`, { exact: true });
}

async function current(form, kind, minutes, source) {
  const input = interval(form, kind);
  const id = await input.getAttribute("id");
  await expect(input).toHaveAccessibleDescription(
    `The interval applies to ordinary rotation and requests. Leave a field empty to inherit its setting. Enter 0 to disable that interval. In use: ${minutes} min (${source})`
  );
  await expect(form.locator(`#${id}-effective`)).toHaveText(`In use: ${minutes} min (${source})`);
}

async function save(page, form, values, stale = false) {
  for (const [kind, minutes] of Object.entries(values)) {
    await interval(form, kind).fill(minutes);
  }
  const action = await form.getAttribute("action");
  const [response] = await Promise.all([
    page.waitForResponse(r => r.request().method() === "POST" && new URL(r.url()).pathname === action),
    form.getByRole("button", { name: "Save", exact: true }).click(),
  ]);
  assert.equal(response.status(), 303);
  if (stale) {
    await expect(form.getByRole("alert")).toContainText("The saved settings changed");
  } else {
    await expect(form.getByRole("status")).toHaveText("Saved.");
  }
}

async function verifyCooldowns(browser, admin, db, baseURL, hydrated) {
  const generations = () => db.prepare("SELECT CollectionId,Generation FROM JukeboxEdition ORDER BY CollectionId").all();
  const initial = generations();
  assert.deepEqual(initial.map(row => row.CollectionId), [10, 20]);
  await hydrated(admin, `/settings/addons/${addonId}`);
  const addonVideo = admin.locator(`#addon-setting-${settingKey.video}`);
  await expect(addonVideo).toHaveValue("60");
  await expect(admin.locator(`#addon-setting-${settingKey.artist}`)).toHaveValue("15");
  await setDefault(admin, "video", "130");
  await setDefault(admin, "artist", "45");
  await setDefault(admin, "video", "-1", false);
  await hydrated(admin, `/settings/addons/${addonId}`);
  await expect(addonVideo).toHaveValue("130");
  await expect(admin.locator(`#addon-setting-${settingKey.artist}`)).toHaveValue("45");
  await expect(admin.getByRole("button", { name: "Disable", exact: true })).toBeVisible();

  const context = await browser.newContext({ baseURL, javaScriptEnabled: false, locale: "en-US" });
  try {
    const page = await context.newPage();
    const other = await context.newPage();
    const collection = page.locator("#collection-cooldowns");
    const item = page.locator("#item-cooldown");
    const otherCollection = other.locator("#collection-cooldowns");
    await page.goto(morning);
    await other.goto(morning);
    await expect(interval(collection, "video")).toHaveValue("");
    await current(collection, "video", 130, "Add-on");
    await current(collection, "artist", 45, "Add-on");
    await save(page, collection, { video: "200", artist: "0" });
    await current(collection, "video", 200, "Collection");
    await current(collection, "artist", 0, "Collection");
    await save(other, otherCollection, { video: "9" }, true);
    await current(otherCollection, "artist", 0, "Collection");

    await page.locator('a[href*="clip=11#item-cooldown"]').click();
    await expect(item.locator('[name="artist_minutes"]')).toHaveCount(0);
    await expect(interval(item, "video")).toHaveValue("");
    await current(item, "video", 200, "Collection");
    await save(page, item, { video: "0" });
    await current(item, "video", 0, "Item override");

    await save(other, otherCollection, { video: "100", artist: "" });
    await page.reload();
    await current(collection, "artist", 45, "Add-on");
    await current(item, "video", 0, "Item override");
    await save(page, item, { video: "" });
    await current(item, "video", 100, "Collection");
    await other.goto(evening);
    await current(otherCollection, "video", 130, "Add-on");
    await current(otherCollection, "artist", 45, "Add-on");

    await save(page, collection, { video: "" });
    await page.locator('a[href*="clip=11#item-cooldown"]').click();
    await current(item, "video", 130, "Add-on");
    // Restore the original installation settings through the same controls.
    // The following refresh also verifies that inheritance follows later edits.
    await setDefault(admin, "video", "60");
    await setDefault(admin, "artist", "15");
    await page.reload();
    await current(item, "video", 60, "Add-on");
    await current(collection, "artist", 15, "Add-on");
    assert.deepEqual(generations(), initial, "policy changes preserve published editions");
    assert.equal(db.prepare("SELECT Enabled FROM AddonInstallation WHERE AddonId=?").get(addonId).Enabled, 1);
    console.log("Hydrated add-on settings and no-JS collection/item forms verified both cooldowns, inheritance, zero, invalid and stale edits, and independent editions without republication.");
  } finally {
    await context.close();
  }
}

module.exports = { verifyCooldowns };
