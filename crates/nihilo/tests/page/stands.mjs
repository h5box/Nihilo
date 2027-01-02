// What stands in the scene of a machine is drawn where the page was told that it stands: stands.mjs PAGE. What is wrong comes out as JSON.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const problems = [], browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await browser.newPage();
page.on("pageerror", (e) => problems.push(e.message));
await page.goto(`file://${process.argv[2]}`);
for (const end = Date.now() + 60000; !(await page.evaluate(() => !!self.nihilo?.stage())); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error("never: the scene");
const drawn = await page.evaluate(() => nihilo.stage().lots().flatMap((l) => l.bodies.filter((b) => b.kind === "thing").map((b) => [b.name, b.pose.at, l.at])));
for (const [name, told, at] of drawn) if (Math.hypot(...told.map((v, k) => v - at[k])) > 0.01) problems.push(`${name} stands at ${told} and is drawn at ${at}`);
await browser.close();
console.log(JSON.stringify({ problems, drawn: drawn.length }));
