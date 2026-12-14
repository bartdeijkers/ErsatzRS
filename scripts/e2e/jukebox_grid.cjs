// Run only on the disposable viewer host, after the two-channel publication checks.
const assert = require("node:assert/strict");
const { expect } = require("@playwright/test");

async function verifyGrid(page, db) {
  const entries = Array.from({length: 748}, (_, i) => ({
    code: String(i + 1).padStart(3, "0"), media_item_id: i + 1,
    title: "Test track " + (i + 1), artist: "Test artist",
  }));
  const edition = {generation:"grid-fixture", title:"Grid", prompt:"Play", entries};
  db.prepare("INSERT INTO Collection (Id,Name,UseCustomPlaybackOrder) VALUES (310,'Grid fixture',0)").run();
  db.prepare("INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document) VALUES (310,?,?,?,?)")
    .run("org.ersatzrs.addon.video-jukebox","fixture",edition.generation,JSON.stringify(edition));
  const failures = [];
  const pageError = error => failures.push(error.message);
  const consoleError = msg => {
    if (/failed_to_cast_marker_node|hydration mismatch|panicked at/i.test(msg.text())) failures.push(msg.text());
  };
  page.on("pageerror", pageError);
  page.on("console", consoleError);
  const grid = page.locator('.jb-grid[data-ready="true"]');
  const row = k => grid.locator('[data-jb-key="' + k + '"]');
  const pending = grid.locator('[name="draft"]');
  const dialog = grid.locator("dialog");
  await page.setViewportSize({width:1440, height:900});
  await page.goto("/collections/jukebox?collection_id=310&focus=745");
  await expect(grid).toBeVisible({timeout:30000});
  await row(747).locator(".jb-pick").press("Space");
  await row(745).locator("td").nth(2).click();
  await expect(grid.locator('tr[aria-selected="true"]')).toHaveCount(2);
  await grid.locator(".jb-menu summary").click();
  await grid.locator(".jb-menu button").nth(2).click();
  await expect(grid.locator("tbody tr")).toHaveCount(2);
  await row(747).locator(".jb-handle").press("ArrowUp");
  await expect(pending).toHaveValue("745 747\n747 745");
  await grid.locator(".jb-footer button").first().click();
  await grid.locator(".jb-tools button").click();
  await expect(grid.locator('tr[aria-selected="true"]')).toHaveCount(2);
  await grid.locator(".jb-selection > button").first().click();
  await dialog.locator("input[inputmode]").fill("015");
  await expect(dialog.getByRole("status")).toContainText("733");
  await dialog.getByRole("radio").last().check();
  await expect(dialog.getByRole("status")).toContainText("4");
  await dialog.locator(".jb-primary").click();
  const mapping = "015 745\n016 747\n745 015\n747 016";
  await expect(pending).toHaveValue(mapping);
  await grid.locator(".jb-footer button").first().click();
  await expect(pending).toHaveValue("");
  await row(745).locator(".jb-handle").click();
  await dialog.getByRole("radio").last().check();
  await dialog.locator("input[inputmode]").fill("015");
  await dialog.locator(".jb-primary").click();
  await expect(pending).toHaveValue(mapping);
  await Promise.all([
    page.waitForResponse(r => r.url().endsWith("/jukebox/renumber") && r.status() === 303),
    grid.locator(".jb-footer button[type=submit]").click(),
  ]);
  await expect(page).toHaveURL(/result=saved&focus=015/);
  await expect(grid).toBeVisible({timeout:30000});
  await expect(row(15)).toContainText("Test track 745");
  const saved = JSON.parse(db.prepare("SELECT Document FROM JukeboxEdition WHERE CollectionId=310").get().Document);
  assert.notEqual(saved.generation, edition.generation);
  const changed = saved.entries.filter((r,i) => r.media_item_id !== i+1);
  assert.deepEqual(changed.map(r=>[r.code,r.media_item_id]),[["015",745],["016",747],["745",15],["747",16]]);

  await row(15).locator(".jb-pick").click();
  await row(16).locator(".jb-pick").click();
  await row(15).evaluate(el=>el.scrollIntoView({block:"center"}));
  const origin = await row(15).locator(".jb-handle").boundingBox();
  const target = await row(13).boundingBox();
  await page.mouse.move(origin.x+12, origin.y+15);
  await page.mouse.down();
  await page.mouse.move(target.x+35, target.y+10, {steps:12});
  await expect(grid.locator(".jb-line")).toBeVisible();
  await expect(grid.locator(".jb-ghost")).toContainText("013–014");
  await page.mouse.up();
  await expect(row(15).locator(".jb-number input")).toHaveValue("013");
  await grid.locator(".jb-footer button").first().click();
  await expect(pending).toHaveValue("");
  // Continue a drag across pages without losing the selection or pointer.
  await row(16).evaluate(el=>el.scrollIntoView({block:"center"}));
  const handle = await row(15).locator(".jb-handle").boundingBox();
  await page.mouse.move(handle.x+10, handle.y+10);
  await page.mouse.down();
  await page.mouse.move(handle.x+10, 892, {steps:20});
  const zone = grid.locator(".jb-turn").last();
  await expect(zone).toBeVisible();
  const next = await zone.boundingBox();
  await page.mouse.move(next.x+40, next.y+17);
  await expect(row(23)).toBeVisible();
  const slot = await row(23).boundingBox();
  await page.mouse.move(slot.x+36, slot.y+10, {steps:12});
  await expect(grid.locator(".jb-ghost")).toContainText("021–022");
  await page.mouse.up();
  await expect(row(15).locator(".jb-number input")).toHaveValue("021");
  await grid.locator(".jb-footer button").first().click();
  await expect(pending).toHaveValue("");
  await page.setViewportSize({width:320,height:780});
  await expect(row(15)).toBeVisible();
  assert.ok(await grid.evaluate(el=>el.scrollWidth<=el.clientWidth+1));
  assert.deepEqual(failures, []);
  page.off("pageerror",pageError);
  page.off("console",consoleError);
  console.log("The hydrated grid moved a non-contiguous selection, swapped four codes, reloaded and undid a drag.");
}
module.exports = {verifyGrid};
