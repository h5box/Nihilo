// Two lamps below a cover, one behind a white disc and one below an open hole, seen from all around: the shine around them has no edge.
// `node halo.mjs PAGE [PICTURE]`: the page of tests/page/lens. What is wrong comes out as JSON; PICTURE gets what the default view shows.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const [, , file, picture] = process.argv, problems = [];
const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
const page = await (await browser.newContext({ viewport: { width: 900, height: 700 }, locale: "en-US", reducedMotion: "reduce" })).newPage();
page.on("pageerror", (e) => problems.push(e.message));
await page.goto(`file://${file}`);
// The rules of the page allow no text as a program, and waitForFunction is one.
for (const end = Date.now() + 60000; !(await page.evaluate(() => self.nihilo?.stage()?.lamps.size === 2)); await page.waitForTimeout(100)) if (Date.now() > end) throw new Error("the page does not show its lamps");
const seen = await page.evaluate(() => {
  const s = nihilo.stage(), { gl, canvas, eye } = s, lamps = [...s.lamps.values()], dot = canvas.width / canvas.clientWidth;
  const shot = (lit) => {
    lamps.forEach((l) => ((l.hue = lit.includes(l) ? [0.1, 0.5, 0.15] : [0, 0, 0]), (l.level = lit.includes(l) ? 1 : 0)));
    s.states(), s.fit(true, performance.now()), s.draw(0, true);
    const px = new Uint8Array(canvas.width * canvas.height * 4);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, px);
    return px;
  };
  // Whoever walks around casts no shadow anew: the page does not either, and it takes ten times as long as the picture.
  s.unlit();
  const out = [];
  for (const l of lamps) for (const tilt of [0.35, 0.7, 1.1, 1.4]) for (let k = 0; k < 360; k += 30) {
    // So near that the disc is more than its smoothed edge also from low down.
    Object.assign(eye, { tilt, turn: (k * Math.PI) / 180, near: 0.45 });
    const dark = shot([]), lit = shot([l]), lens = s.lens(), at = s.placed(l.board, l.part, l.at).at;
    // How green a point of the world is, or how much greener a patch around it became.
    const patch = (p, dark) => {
      const [x, y] = s.project(p).map((v) => Math.round(v * dot));
      let sum = 0;
      const wide = dark ? 2 : 0;
      for (let i = -wide; i <= wide; i++) for (let j = -wide; j <= wide; j++) { const q = 4 * ((canvas.height - 1 - y - j) * canvas.width + x + i) + 1; sum += lit[q] - (dark?.[q] ?? 0); }
      return sum / (2 * wide + 1) ** 2;
    };
    // The upper side of the disc is 8 mm above the lamp, and 8 mm wide. The first lamp of the board lies behind it.
    const behind = at[0] < 30, middle = behind ? [at[0], at[1], at[2] + 8] : at, ring = (far) => Array.from({ length: 48 }, (_, i) => (i * Math.PI) / 24).map((a) => patch(middle.map((v, k) => v + far * (Math.cos(a) * lens.right[k] + Math.sin(a) * lens.up[k])), dark));
    const disc = Array.from({ length: 12 }, (_, i) => (i * Math.PI) / 6).map((a) => patch([middle[0] + 2 * Math.cos(a), middle[1] + 2 * Math.sin(a), middle[2]]));
    out.push({ behind, tilt, k, ring: ring(behind ? 6.5 : 9.5), disc, core: patch(at, dark) });
  }
  return out;
});
const mean = (v) => v.reduce((a, b) => a + b, 0) / v.length, jump = (v) => Math.max(...v.map((x, i) => Math.abs(x - v[(i + 1) % v.length])));
const told = seen.map(({ behind, tilt, k, ring, disc, core }) => ({ behind, tilt, k, ring: mean(ring), jump: jump(ring), disc: mean(disc), uneven: Math.max(...disc) - Math.min(...disc), core }));
if (picture) {
  await page.evaluate(() => { const s = nihilo.stage(); Object.assign(s.eye, { turn: -0.6, tilt: 0.6, near: 1 }); for (const l of s.lamps.values()) (l.hue = [0.1, 0.5, 0.15]), (l.level = 1); s.states(), s.unlit(), s.redraw(); });
  await page.waitForTimeout(1500);
  await page.screenshot({ path: picture });
}
await browser.close();
console.log(JSON.stringify({ problems, seen: told }));
