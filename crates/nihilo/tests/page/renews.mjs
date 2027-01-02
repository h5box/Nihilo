// A page that is opened as a file while its board is still being laid out becomes the finished one by itself, and who looks at it stays where he was: renews.mjs PROJECT NIHILO.
import { createRequire } from "node:module";
import { spawn } from "node:child_process";
const { chromium } = createRequire(import.meta.url)("playwright");
const [, , project, nihilo] = process.argv, problems = [];

const run = spawn(nihilo, ["view", "--page"], { cwd: project, stdio: ["ignore", "ignore", "pipe"] });
let said = "";
const ended = new Promise((done) => run.on("exit", done));
await new Promise((done, not) => { run.stderr.on("data", (d) => { said += d; if (said.includes("can be opened already")) done(); }), run.on("exit", () => not(new Error(`there never was a draft: ${said}`))); });

const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await browser.newPage({ viewport: { width: 1000, height: 640 } });
page.on("pageerror", (e) => problems.push(e.message));
page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
page.setDefaultTimeout(240000);
await page.goto(`file://${project}/build/page.html`);
const ready = () => page.waitForFunction(() => self.nihilo?.stage?.()?.frames > 0);
await ready();
const stands = () => page.evaluate(() => ({ draft: nihilo.blocks.draft?.peek() ?? null, model: nihilo.scene().models[0], eye: nihilo.stage().eye, tab: nihilo.view.tab() })).then(({ model, ...is }) => ({ ...is, routed: model.routed, early: !!model.early }));
const first = await stands();
// A fast computer has laid out a first board before the browser stands: that one is a draft as well, and says so.
if (first.draft === null || (first.routed && !first.early)) problems.push(`this is no draft: ${JSON.stringify(first)}`);
await page.getByRole("tab", { name: "Board" }).click();
await page.getByText("This page updates itself").first().waitFor();
await page.evaluate(() => { const s = nihilo.stage(); s.stands_at({ ...s.eye, turn: 1.1, tilt: 0.9, near: 0.7 }); });
await page.evaluate(() => { self.mine = true; });

// While somebody has a hand on it it stays what it is.
await page.mouse.move(200, 300), await page.mouse.down();
if ((await ended) !== 0) problems.push(`it has failed: ${said}`);
await page.waitForTimeout(5000);
if (!(await page.evaluate(() => self.mine === true))) problems.push("it was taken out of a hand");
await page.mouse.up();
await page.waitForFunction(() => self.nihilo?.blocks && !self.nihilo.blocks.draft && self.nihilo.stage()?.frames > 0);
const last = await stands();
if (!last.routed || last.early) problems.push(`this is not the finished one: ${JSON.stringify(last)}`);
if (last.tab !== "board" || Math.abs(last.eye.tilt - 0.9) > 1e-6 || Math.abs(last.eye.near - 0.7) > 1e-6) problems.push(`who looks at it has been moved: ${JSON.stringify(last)}`);
// And that one is the last.
await page.evaluate(() => { self.mine = true; });
await page.waitForTimeout(3000);
if (!(await page.evaluate(() => self.mine === true))) problems.push("the finished one begins anew");
await browser.close();
console.log(JSON.stringify({ problems, first, last }));
