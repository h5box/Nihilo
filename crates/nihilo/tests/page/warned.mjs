// What the page of a device warns of before anybody has touched it, and again after another scenario was chosen.
// `node warned.mjs PAGE`; what it reads comes out as JSON.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const problems = [], browser = await chromium.launch();
const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: "en-US", reducedMotion: "reduce" })).newPage();
page.on("pageerror", (e) => problems.push(e.message));
await page.goto(`file://${process.argv[2]}`);
const warned = async () => (await page.locator("ul.found li.warning").first().waitFor({ timeout: 60000 }), page.locator("ul.found li.warning").allInnerTexts());
const first = await warned();
await page.getByLabel("Scenario").selectOption("works");
for (const end = Date.now() + 60000; (await page.evaluate(() => nihilo.now.scenario())) !== "works"; await page.waitForTimeout(100)) if (Date.now() > end) throw new Error("the scenario does not begin");
const later = await warned();
await browser.close();
console.log(JSON.stringify({ problems, first, later }));
