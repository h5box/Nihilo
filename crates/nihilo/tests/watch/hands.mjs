// Hands on a page of `nihilo watch`: hands.mjs PAGE. It pulls at the machine, moves a slider, stops it and lets go. What is wrong comes out as JSON.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const problems = [], wrong = (...words) => problems.push(words.join(" "));
const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await (await browser.newContext({ viewport: { width: 1000, height: 700 }, locale: "en-US" })).newPage();
page.on("pageerror", (e) => wrong(e.message));
await page.goto(`file://${process.argv[2]}`);

/** The rules of the page allow no text as a program, and waitForFunction is one. */
async function until(what, look) {
  for (const end = Date.now() + 60000; !(await look()); await page.waitForTimeout(50)) {
    if (Date.now() > end) throw new Error(`never: ${what}`);
  }
}
const shoulder = () => page.evaluate(() => watched.row()[7 + 7 * watched.poses().length + 6 * watched.setup.joints.findIndex((j) => j.name === "shoulder")]);
const hand = () => page.evaluate(() => watched.poses().at(-1).at);
const far = (a, b) => Math.hypot(...a.map((x, i) => x - b[i]));

try {
  await until("a first row", () => page.evaluate(() => !!self.watched?.row()));
  if (!(await page.textContent(".notice")).startsWith("Only to be looked at")) wrong("the first line does not say what the page is for");
  await until("the end of the plan", () => page.evaluate(() => !document.querySelector('.plans [aria-pressed="true"]')));
  await page.waitForTimeout(500);

  // Pulled to the side the hand follows, and goes back when nobody pulls.
  const before = await hand();
  const at = await page.evaluate(() => {
    const last = watched.poses().length - 1, box = document.querySelector("canvas").getBoundingClientRect(), [x, y] = watched.project(watched.poses()[last].at);
    for (let d = -40; d < 40; d += 4) if (watched.hit(x, y + d)?.link >= last - 1) return [x + box.left, y + d + box.top];
    return null;
  });
  if (!at) throw new Error("the hand cannot be taken hold of");
  await page.mouse.move(...at);
  await page.mouse.down();
  await page.mouse.move(at[0] + 150, at[1], { steps: 5 });
  await until("a hand that follows", async () => far(await hand(), before) > 0.004);
  await page.mouse.up();
  await until("a hand that goes back", async () => far(await hand(), before) < 0.001);
  if ((await page.$$(".pull *")).length) wrong("the cord stays when nobody pulls");

  // Somewhere beside it one turns the view and moves nothing.
  const turn = await page.evaluate(() => watched.camera.turn);
  await page.mouse.move(30, 300);
  await page.mouse.down();
  await page.mouse.move(130, 300, { steps: 3 });
  await page.mouse.up();
  if ((await page.evaluate(() => watched.camera.turn)) === turn || far(await hand(), before) > 0.001) wrong("beside the machine one does not turn the view alone");

  // A slider sends its joint there. Stopped, the arm comes down; let go, it holds where it is.
  await page.evaluate(() => {
    const slider = document.querySelector('input[aria-label="shoulder"]');
    slider.value = 30;
    slider.dispatchEvent(new Event("input"));
  });
  await until("a shoulder at 30 degrees", async () => Math.abs((await shoulder()) - Math.PI / 6) < 0.01);
  await page.click(".stop");
  await until("an arm that comes down", async () => (await shoulder()) > Math.PI / 6 + 0.1);
  await page.click(".stop");
  await page.waitForTimeout(700);
  const held = await shoulder();
  await page.waitForTimeout(500);
  if (Math.abs((await shoulder()) - held) > 0.01) wrong("the arm does not hold after the stop was let go");
  const broken = await page.evaluate(() => watched.broken);
  if (broken) wrong(broken);
} catch (e) {
  wrong(e.message);
}
await browser.close();
process.stdout.write(JSON.stringify(problems));
