// Hands on the page of a machine: hands.mjs PAGE. It pulls at the arm, moves a slider, stops it and lets go. What is wrong comes out as JSON.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const problems = [], wrong = (...words) => problems.push(words.join(" "));
const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await (await browser.newContext({ viewport: { width: 1000, height: 700 }, locale: "en-US" })).newPage();
page.on("pageerror", (e) => wrong(e.message));
await page.goto(`file://${process.argv[2]}`);

/** The rules of the page allow no text as a program, and waitForFunction is one. */
async function until(what, look) {
  for (const end = Date.now() + 60000; !(await look()); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error(`never: ${what}`);
}
const angle = (joint) => page.evaluate((joint) => nihilo.valueOf(`angle ${joint}`), joint);
const hand = () => page.evaluate(() => { const { poses } = nihilo.now.row; return [...poses.slice(-7, -4)]; });
const far = (a, b) => Math.hypot(...a.map((x, i) => x - b[i])), turned = () => page.evaluate(() => nihilo.stage().eye.turn);

try {
  await until("a first row", () => page.evaluate(() => nihilo?.now.row?.at > 0.3));
  // Pulled to the side the hand follows, and goes back when nobody pulls.
  const before = await hand();
  const at = await page.evaluate(() => {
    const s = nihilo.stage(), last = nihilo.scene().links.length - 1, box = document.querySelector("canvas.scene").getBoundingClientRect(), [x, y] = s.project(s.on(last, [0, 0, 0]));
    for (let d = -40; d < 40; d += 4) if (s.pick(x, y + d)?.link >= last - 1) return [x + box.left, y + d + box.top];
    return null;
  });
  if (!at) throw new Error("the hand cannot be taken hold of");
  await page.mouse.move(...at);
  await page.mouse.down();
  await page.mouse.move(at[0] + 150, at[1], { steps: 5 });
  await until("a hand that follows", async () => far(await hand(), before) > 0.004);
  if (!(await page.locator("svg.cord line").count())) wrong("nothing shows how it is pulled");
  await page.mouse.up();
  await until("a hand that goes back", async () => far(await hand(), before) < 0.001);
  if (await page.locator("svg.cord line").count()) wrong("the cord stays when nobody pulls");

  // Somewhere beside it one turns the view and moves nothing.
  const turn = await turned();
  await page.mouse.move(30, 300);
  await page.mouse.down();
  await page.mouse.move(130, 300, { steps: 3 });
  await page.mouse.up();
  if ((await turned()) === turn || far(await hand(), before) > 0.001) wrong("beside the machine one does not turn the view alone");

  // A slider sends its joint there. Stopped, the arm comes down; let go, it holds where it is.
  await page.evaluate(() => nihilo.move({ shoulder: Math.PI / 6 }));
  await until("a shoulder at 30 degrees", async () => Math.abs((await angle("shoulder")) - Math.PI / 6) < 0.01);
  const stop = page.locator(".bar button.stop");
  await stop.click();
  await until("an arm that comes down", async () => (await angle("shoulder")) > Math.PI / 6 + 0.1);
  // It falls faster than its numbers were made for, and that is told in words.
  await until("a joint beyond its numbers", async () => /outside the validated range/.test((await page.locator(".found .warning").allInnerTexts()).join()));
  await stop.click();
  await page.waitForTimeout(700);
  const held = await angle("shoulder");
  await page.waitForTimeout(500);
  if (Math.abs((await angle("shoulder")) - held) > 0.01) wrong("the arm does not hold after the stop was let go");
  const broken = await page.evaluate(() => nihilo.now.broken());
  if (broken) wrong(broken);
} catch (e) { wrong(e.message); }
await browser.close();
process.stdout.write(JSON.stringify(problems));
