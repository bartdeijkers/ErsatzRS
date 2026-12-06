// Configure the public request URL on the isolated add-on used by the stream gate.
const { chromium, expect } = require("@playwright/test");

async function saveRequestUrl(origin, addonId, publicOrigin) {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({ locale: "en-US" });
    await page.goto(origin + "/settings/addons/" + encodeURIComponent(addonId));
    await page.waitForFunction(() => window.__ersatzrs_hydrated === true);
    const field = page.locator("#addon-setting-PUBLIC_BASE_URL");
    const row = page.getByTestId("addon-setting-row").filter({ has: field });
    await expect(field).toHaveValue(publicOrigin);
    for (const [value, effective] of [[origin + "/tv", origin + "/tv"], ["", publicOrigin]]) {
      await page.waitForFunction(() => window.__ersatzrs_hydrated === true);
      await field.fill(value);
      await row.getByRole("button", { name: "Save", exact: true }).click();
      await expect(row.getByRole("status")).toHaveText("Saved.");
      await page.reload();
      await expect(field).toHaveValue(effective);
    }
  } finally {
    await browser.close();
  }
}

saveRequestUrl(...process.argv.slice(2)).catch(error => {
  console.error(error);
  process.exitCode = 1;
});
