// What a camera of the machine sees, in the panel of the page: the very picture that a brain gets, and only as long as somebody looks at it.
"use strict";
const { chromium } = require("playwright");

const wire = process.argv[2], at = wire.replace(/^ws/, "http").replace(/wire$/, "");

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 }, locale: "en-US" }), problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.setDefaultTimeout(240000);
  const until = async (what, look) => { for (const end = Date.now() + 240000; !(await look()); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error(`never: ${what}`); };

  // Somebody else, who gets the same pictures and lets the time go by.
  const brain = new WebSocket(wire), waiting = new Map(), pictures = [];
  brain.binaryType = "arraybuffer";
  brain.onmessage = ({ data }) => {
    if (typeof data === "string") { const said = JSON.parse(data); return waiting.get(said.id)?.(said); }
    const v = new DataView(data);
    if (v.getUint8(0) === 3) pictures.push({ at: v.getFloat64(8, true), wide: v.getUint16(16, true), high: v.getUint16(18, true), pixels: Buffer.from(data, 20) });
  };
  await new Promise((done, not) => { brain.onopen = done, brain.onerror = not; });
  let count = 0;
  const ask = (request) => new Promise((done, not) => { const id = ++count; waiting.set(id, (said) => (said.error ? not(new Error(JSON.stringify(said.error))) : done(said))), brain.send(JSON.stringify({ ...request, id })); });

  await page.goto(at);
  await until("the scene", () => page.evaluate(() => !!self.nihilo?.stage()).catch(() => false));
  const shut = page.locator("summary", { hasText: "Camera Eye" });
  await shut.waitFor();
  const shown = () => page.evaluate(() => nihilo.now.sights.get("eye")?.at ?? null);
  if ((await shown()) !== null) throw new Error("a picture came before anybody looked");
  await shut.click();
  await until("the first picture", async () => (await shown()) !== null);

  // In the smallest of its pictures, five in a second.
  await ask({ do: "sees", of: ["eye"], mode: 1, one_in: 20 });
  await ask({ do: "step", seconds: 0.4 });
  const last = pictures.at(-1);
  if (!last || Math.abs(last.at - 0.4) > 0.011) throw new Error(`the brain has ${pictures.map((p) => p.at)}`);
  await until("the same moment on the page", async () => Math.abs((await shown()) - last.at) < 1e-9);
  const drawn = await page.evaluate(() => {
    const c = document.querySelector("canvas.sight"), all = c.getContext("2d").getImageData(0, 0, c.width, c.height).data, out = new Uint8Array(3 * c.width * c.height);
    for (let i = 0, k = 0; i < all.length; i += 4, k += 3) out.set(all.subarray(i, i + 3), k);
    let text = "";
    for (let i = 0; i < out.length; i += 32768) text += String.fromCharCode(...out.subarray(i, i + 32768));
    return { wide: c.width, high: c.height, pixels: btoa(text), box: c.getBoundingClientRect().width };
  });
  if (drawn.wide !== last.wide || drawn.high !== last.high || !Buffer.from(drawn.pixels, "base64").equals(last.pixels)) throw new Error("the page shows another picture than the brain gets");
  if (new Set(last.pixels).size < 20 || drawn.box < 200) throw new Error(`nothing to be seen: ${new Set(last.pixels).size} shades, ${drawn.box} pixels wide`);
  if (process.argv[3]) await page.screenshot({ path: process.argv[3] });

  await shut.click();
  await page.locator("canvas.sight").waitFor({ state: "detached" });
  // Its `stop` comes before the next step: the page has the answer to whatever it asked last.
  await until("nobody looks", () => page.evaluate(() => nihilo.now.cameras.peek().eye && !document.querySelector("canvas.sight")));
  await page.waitForTimeout(300);
  await ask({ do: "step", seconds: 0.4 });
  await page.waitForTimeout(300);
  if (Math.abs((await shown()) - last.at) > 1e-9) throw new Error("pictures still come though nobody looks");
  if (problems.length) throw new Error(problems.join("\n"));
  brain.close();
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
