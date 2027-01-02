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
// On a telephone it lies over the picture from one side to the other, and it stays: the device has its place below it.
await page.setViewportSize({ width: 390, height: 844 });
const lies = () => page.evaluate(() => { const s = nihilo.stage(), room = s.canvas.getBoundingClientRect(); return [document.querySelector("ul.found li.warning").getBoundingClientRect().bottom - room.top, s.covered[0]]; });
let [words, free] = await lies();
for (const end = Date.now() + 10000; free < words - 1 && Date.now() < end; [words, free] = await lies()) await page.waitForTimeout(100);
if (free < words - 1) problems.push(`the warning reaches down to ${words} px, and the picture begins at ${free}`);
await browser.close();
console.log(JSON.stringify({ problems, first, later }));
