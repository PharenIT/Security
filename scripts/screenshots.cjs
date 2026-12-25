// Writes the README screenshots into docs/ from the preview's demo data.
// Start the preview first (`node scripts/preview.cjs`), then run this with Playwright
// installed and CHROMIUM_PATH pointing to a Chromium binary.
const path = require("node:path");
const { chromium } = require("playwright");

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
  try {
    const open = async colorScheme => {
      const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2, colorScheme });
      await page.goto("http://localhost:4173");
      return page;
    };
    const page = await open("dark");
    const click = name => page.getByRole("button", { name, exact: true }).first().click();
    const tab = name => page.locator("main button").filter({ hasText: new RegExp("^" + name) }).first().click();
    // The wait lets the view's transition end.
    const shot = async (on, name) => { await on.waitForTimeout(900); await on.screenshot({ path: path.resolve(__dirname, "../docs", name + ".png") }); };
    await shot(page, "overview");
    await click("Prüfungen"); await page.locator("[data-scan]").first().click();
    await shot(page, "check");
    await tab("Endpunkte"); await shot(page, "endpoints");
    await page.locator('[data-part="map"]').scrollIntoViewIfNeeded(); await page.locator("main").evaluate(m => m.scrollBy(0, m.clientHeight / 1.4)); await shot(page, "map");
    await click("Befunde"); await shot(page, "findings");
    await shot(await open("light"), "overview-light");
  } finally {
    await browser.close();
  }
})().catch(e => { console.error(e); process.exit(1); });
