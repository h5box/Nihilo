// Plays a scenario with the machine that its page brings, without a browser: drive.mjs PAGE SCENARIO [MOTION.csv]. What comes out every 10 ms is its
// time, the places of the joints and where the first link is, and what of its joints was beyond its numbers. With a table of `nihilo sim` also how
// far joints and links were from there.
import { readFileSync } from "node:fs";

const [page, scenario, file] = process.argv.slice(2), text = readFileSync(page, "utf8");
const part = (id) => text.match(new RegExp(`id="${id}"[^>]*>([^<]*)<`))[1], blank = text.match(/id="module" data-blank="([^"]*)"/)[1];
if (blank) throw new Error("a machine has no empty flash");
const Own = new Function(`${JSON.parse(part("worker"))}\nreturn Own;`)();
const { scene, own } = JSON.parse(part("data")), { setup } = own, plan = setup.plans.find((p) => p.name === scenario);
let marks = null, ended = null;
const machine = new Own(new WebAssembly.Module(Buffer.from(part("module"), "base64")), setup, (m) => { if (m.is === "marks") marks = m; if (m.is === "done") ended = m.scenario; });
machine.begin(scenario);

const count = setup.joints.length, angles = (values) => setup.joints.map((_, i) => values[2 + 6 * i]), rows = [], poses = [];
const look = () => { const r = machine.row(); rows.push([machine.now(), ...angles(r.values), ...r.poses.slice(0, 7)]), poses.push(r.poses); };
const begun = performance.now();
look();
while (machine.now() < plan.seconds - 1e-9) machine.onward(0.01), look();
const pace = plan.seconds / ((performance.now() - begun) / 1000);
// Its end is told by the step after it.
machine.onward(2 * setup.step);

/** Where all links are, seven numbers for each, with the joints at these places. */
const { filmMath } = new Function(`${readFileSync(new URL("../../page/solids.js", import.meta.url), "utf8").replace(/^export .*$/gm, "")}\nreturn { filmMath };`)();
const posed = new Function("filmMath", `${readFileSync(new URL("../../page/poses.js", import.meta.url), "utf8").replace(/^import .*$/gm, "").replaceAll("export ", "")}\nreturn posed;`)(filmMath);
function against(table) {
  const [head, ...lines] = table.trim().split("\n").map((l) => l.split(",")), full = lines.map((l) => l.map(Number));
  const where = setup.joints.map((j) => head.findIndex((n) => n === `${j.name}.${j.slides ? "position" : "angle"}`)), base = head.indexOf("base.x");
  const out = { joints: setup.joints.map(() => 0), link: null, metres: 0, seconds: 0 };
  let k = 0;
  rows.forEach((row, i) => {
    while (k < full.length - 1 && full[k][0] < row[0] - 1e-7) k++;
    if (Math.abs(full[k][0] - row[0]) > 1e-5) return;
    out.seconds = row[0];
    const theirs = where.map((c) => full[k][c]);
    theirs.forEach((x, j) => (out.joints[j] = Math.max(out.joints[j], Math.abs(x - row[1 + j]))));
    const stood = base < 0 ? undefined : { at: full[k].slice(base, base + 3), turn: full[k].slice(base + 3, base + 7) };
    const all = posed(scene.links, new Map(setup.joints.map((j, n) => [j.link, theirs[n]])), stood);
    scene.links.forEach((l, n) => {
      const far = Math.hypot(...[0, 1, 2].map((a) => all[7 * n + a] - poses[i][7 * n + a]));
      if (far > out.metres) (out.metres = far), (out.link = l.name);
    });
  });
  return out;
}
const beyond = setup.joints.filter((_, i) => marks?.beyond[i]).map((j) => j.name);
process.stdout.write(JSON.stringify({ pace, ended, beyond, first: marks?.first ?? null, joints: setup.joints, count, rows, against: file ? against(readFileSync(file, "utf8")) : null }));
