// Plays a plan with the machine that a page of `nihilo watch` brings: play.mjs PAGE PLAN, without a browser. Every hundredth of a second comes out as
// its time and the places of the joints.
import { readFileSync } from "node:fs";

const [page, name] = process.argv.slice(2), text = readFileSync(page, "utf8");
const part = (id) => text.match(new RegExp(`id="${id}"[^>]*>([^<]*)<`))[1];
const Engine = new Function(`${JSON.parse(part("engine"))}\nreturn Engine;`)();
const { setup, film } = JSON.parse(part("data")), rows = [];
const engine = new Engine(new WebAssembly.Module(Buffer.from(part("module"), "base64")), setup, (m) => m.row && rows.push(m.row));
const every = Math.round(0.01 / setup.step);
engine.start(name);
const { seconds } = setup.plans.find((p) => p.name === name), begun = performance.now();
engine.show();
while (engine.now() < seconds - 1e-9) engine.run(every), engine.show();
const pace = seconds / ((performance.now() - begun) / 1000), first = 7 + 7 * film.links.length;
process.stdout.write(JSON.stringify({ pace, only: setup.only, rows: rows.map((r) => [r[0], ...setup.joints.map((_, i) => r[first + 6 * i])]) }));
