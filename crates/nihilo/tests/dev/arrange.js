// Somebody arranges the page of `nihilo dev` by hand and saves: `view.toml` says it, the page is so, and follows the file from then on.
"use strict";
const { chromium } = require("playwright");
const fs = require("fs");

const at = process.argv[2].replace(/^ws/, "http").replace(/wire$/, ""), FILE = "view.toml";
const has = (text, ...words) => { for (const w of words) if (!text.includes(w)) throw new Error(`no ${w} in ${text}`); };

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 }, locale: "en-US" }), problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.setDefaultTimeout(240000);
  const until = async (what, look) => { for (const end = Date.now() + 240000; !(await look()); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error(`never: ${what}`); };
  const tabs = () => page.getByRole("tab").allTextContents();
  const button = (name) => page.getByRole("button", { name, exact: true });
  await page.goto(at);
  // The page that waits for the first one goes away by itself.
  await page.locator("canvas.scene").waitFor();
  await until("the scene", () => page.evaluate(() => !!self.nihilo?.stage()));
  // The layout of the board comes later, and with it the last sheets.
  await until("the board", async () => (await tabs()).includes("Board"));
  const before = await tabs();

  await button("Customize page").click();
  await button("New panel").click();
  const own = page.locator(".own").first();
  await own.getByLabel("Name").first().fill("Cockpit");
  await own.getByLabel("Name").first().blur();
  await page.locator(".own").first().getByText("Add items").click();
  const offered = page.locator(".own").first().locator(".tick");
  await offered.first().click();
  await page.locator(".own").first().getByRole("searchbox").fill("v3v3");
  await until("only that net", async () => (await offered.count()) > 0 && (await offered.allTextContents()).every((x) => /v3v3/i.test(x)));
  await offered.first().click();
  await until("two things in it", async () => (await page.locator(".own .sorts li").count()) === 2);
  // The keyboard moves the second one up, and the hand the first one down again.
  await page.locator(".own .sorts .grip").nth(1).press("ArrowUp");
  await until("the voltage first", async () => /v3v3/i.test(await page.locator(".own .sorts li input").first().inputValue()));
  await button("Plot").click();
  await button("Remove Thermal").click();
  await button("Save current view").click();
  await button("Dark").click();
  await page.locator(".sorts").first().scrollIntoViewIfNeeded();
  const [grip, row] = [page.locator(".sorts").first().locator(".grip").first(), page.locator(".sorts").first().locator("li").first()];
  const first = await row.textContent(), box = await grip.boundingBox(), tall = (await row.boundingBox()).height;
  await page.mouse.move(box.x + 8, box.y + 8), await page.mouse.down(), await page.mouse.move(box.x + 8, box.y + 8 + 1.1 * tall, { steps: 6 }), await page.mouse.up();
  await until("the first tab second", async () => (await page.locator(".sorts").first().locator("li").nth(1).textContent()) === first);
  if (fs.existsSync(FILE)) throw new Error("the file is there before anybody saved it");
  await button("Save").click();
  await until("the file", () => fs.existsSync(FILE));
  const text = fs.readFileSync(FILE, "utf8");
  has(text, 'name = "Cockpit"', 'as = "number"', 'theme = "dark"', "[[look]]", '"run", "Cockpit"');
  if (/tabs = .*"heat"/.test(text)) throw new Error(`heat is still a tab: ${text}`);
  // The program has read it, and the page is as it was arranged.
  await until("the arrangement by its file", () => page.evaluate(() => nihilo.arranged()?.panels[0]?.id === "own Cockpit" && nihilo.arranged().tabs[1] === "own Cockpit"));
  const after = await tabs();
  if (after[1] !== "Cockpit" || !after.includes("More") || after.includes("Thermal")) throw new Error(`tabs are ${after}`);
  await page.getByRole("tab", { name: "Cockpit" }).click();
  await until("both in the panel", async () => (await page.locator(".sheet .row .num, .sheet .act, .sheet .knob").count()) >= 2);
  if ((await page.evaluate(() => getComputedStyle(document.body).colorScheme)) !== "dark") throw new Error("it is not dark");
  await page.getByRole("tab", { name: "More" }).click();
  await page.locator(".sheet").getByRole("button", { name: "Thermal" }).click();
  if (!(await tabs()).includes("Thermal")) throw new Error("what stands under more does not open");

  // A mistake in the file is said, and what is right in it holds.
  fs.writeFileSync(FILE, text.replace('"run", "Cockpit"', '"rum", "Cockpit"'));
  await until("the mistake", async () => (await page.locator(".found").textContent()).includes("there is no sheet `rum`"));
  has(await page.locator(".found").textContent(), "view.toml:2");
  await until("without that tab", async () => (await tabs())[0] === "Cockpit");
  fs.unlinkSync(FILE);
  await until("as before", async () => (await tabs()).join() === before.join());
  if (problems.length) throw new Error(problems.join("\n"));
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
