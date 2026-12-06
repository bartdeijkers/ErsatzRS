// Runs against the synthetic WSL host started by jukebox_clip_change.py --votes.
const { chromium, expect } = require("@playwright/test");

async function verify(origin, graphicId) {
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage({ javaScriptEnabled: false, locale: "en-US" });
    await page.goto(origin + "/blocks/21?spacing=new");
    const preset = page.locator('form[action$="/spacing-presets/save"]');
    await preset.locator('[name="name"]').fill("Late rotation");
    await preset.locator('[name="after_items"]').fill("3");
    await preset.locator('button[type="submit"]').click();
    const id = new URL(page.url()).searchParams.get("spacing");
    if (!/^[1-9]\d*$/.test(id)) throw new Error("Preset did not save");

    for (const block of [21, 22]) {
      await page.goto(origin + "/blocks/" + block);
      const selector = page.locator('select[name="item_smart_shuffle_preset"]');
      await selector.selectOption({ label: "Late rotation" });
      await page.locator('button[form="block-items-fallback-form"][value="save"]').click();
      await page.goto(origin + "/blocks/" + block);
      await expect(selector).toHaveValue("named:" + id);
    }
    await page.goto(origin + "/blocks/22?spacing=" + id);
    await preset.locator('[name="after_items"]').fill("7");
    await preset.locator('button[type="submit"]').click();
    await page.goto(origin + "/blocks/21?spacing=" + id);
    await expect(preset.locator('[name="after_items"]')).toHaveValue("7");

    await page.goto(origin + "/collections/jukebox?collection_id=10");
    await page.locator('a[href$="clip=15#item-cooldown"]').click();
    const field = page.locator('#item-cooldown [name="video_minutes"]');
    await expect(field).toHaveValue("4");
    await field.fill("7");
    await page.locator('#item-cooldown button[type="submit"]').click();
    await expect(field).toHaveValue("7");
    await page.reload();
    await expect(field).toHaveValue("7");

    const graphic = origin + "/graphics-elements/" + graphicId;
    await page.goto(graphic);
    const template = page.getByRole('textbox', { name: 'Template', exact: true });
    const before = await template.inputValue();
    if (!before.includes("{{ JukeboxCrawl }}")) throw new Error("Missing installed crawl template");
    await template.fill(before.replaceAll("&H0000CCFF", "&H0000FF00"));
    await page.locator("[data-save-graphics-element]:visible").click();
    await page.goto(graphic);
    await expect(template).toHaveValue(/&H0000FF00/);
    const interactive = await browser.newPage({ locale: "en-US" });
    await interactive.goto(origin + "/blocks/22");
    await interactive.waitForFunction(() => window.__ersatzrs_hydrated === true);
    await interactive.locator(".block-editor-js tbody tr").first().locator("td").first().click();
    await interactive.locator(".block-editor-js details > summary").filter({ hasText: "Smart Shuffle" }).click();
    const linked = interactive.getByRole("combobox", { name: "Spacing preset", exact: true });
    await expect(linked).toBeEnabled();
    await expect(linked).toHaveValue("named:" + id);
    console.log("Browser verified two linked blocks, a shared preset edit, item cooldown and saved ticker style.");
  } finally {
    await browser.close();
  }
}

verify(process.argv[2], process.argv[3]).catch(error => {
  console.error(error);
  process.exitCode = 1;
});
