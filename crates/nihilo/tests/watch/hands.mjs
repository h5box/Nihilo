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

  // Pointed at, a link shows the curves of its joint, and they go on.
  await page.mouse.click(...at);
  await until("curves of the last joint", () => page.evaluate(() => document.querySelector('.name[aria-expanded="true"]')?.textContent.match(/^(roll|aside)$/) && document.querySelectorAll(".curves polyline").length === 3));
  const points = () => page.evaluate(() => [...document.querySelectorAll(".curves polyline")].map((l) => l.getAttribute("points")).join("|"));
  const drawn = await points();
  await until("curves that go on", async () => (await points()) !== drawn);
  if ((await page.$$(".curves .limit")).length !== 6) wrong("the curves do not show how far the numbers of the joint go");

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
  // It falls faster than its numbers were made for, and that is told in words and on the machine.
  await until("a joint beyond its numbers", () => page.evaluate(() => !document.querySelector(".beyond-note").hidden && watched.stage.bodies.some((b) => b.colour === "#e2812c")));
  await page.click(".stop");
  await page.waitForTimeout(700);
  const held = await shoulder();
  await page.waitForTimeout(500);
  if (Math.abs((await shoulder()) - held) > 0.01) wrong("the arm does not hold after the stop was let go");

  // On a narrow phone nothing hangs over the side, and nothing is too small for a finger.
  const phone = await (await browser.newContext({ viewport: { width: 360, height: 740 }, hasTouch: true, isMobile: true, locale: "zh-CN" })).newPage();
  phone.on("pageerror", (e) => wrong(e.message));
  await phone.goto(`file://${process.argv[2]}`);
  await until("a first row on a phone", () => phone.evaluate(() => !!self.watched?.row()));
  const says = await phone.evaluate(() => [...document.querySelectorAll("h1, .plans button:first-child, .joint .name")].map((e) => e.textContent).join(" "));
  if (says !== "六轴机械臂 往返运动 底座旋转 肩 肘 腕俯仰 腕偏航 腕旋转") wrong("in Chinese it says", says);
  const tiny = await phone.evaluate(() => [...document.querySelectorAll("#page *")].filter((e) => [...e.childNodes].some((n) => n.nodeType === 3 && n.data.trim()) && parseFloat(getComputedStyle(e).fontSize) < 13).map((e) => e.textContent));
  if (tiny.length) wrong("too small to read are:", ...tiny);
  const [over, small] = await phone.evaluate(() => [document.documentElement.scrollWidth - innerWidth, [...document.querySelectorAll("button, input, summary")].filter((e) => e.getClientRects().length && e.getBoundingClientRect().height < 36).map((e) => e.textContent || e.ariaLabel)]);
  if (over > 0 || small.length) wrong(`on a phone it is ${over} too wide, and too small are:`, ...small);
  const broken = await page.evaluate(() => watched.broken);
  if (broken) wrong(broken);
} catch (e) {
  wrong(e.message);
}
await browser.close();
process.stdout.write(JSON.stringify(problems));
