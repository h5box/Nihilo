// Plays the stories of a device with the simulation that its page has: play.mjs SETUP.json MODULE.wasm > told.json. The names that the page
// knows become numbers again, and each message gets its moment.
import { readFileSync } from "node:fs";

const text = (name) => readFileSync(new URL(`../../page/${name}`, import.meta.url), "utf8");
const { Own, STRIDE } = new Function(`${text("simulator.js")}\n${text("device.js")}\nreturn { Own, STRIDE };`)();
const [setup, wasm] = process.argv.slice(2), read = JSON.parse(readFileSync(setup, "utf8"));
const part = (id) => read.parts.findIndex((p) => p[0] === id), number = (id) => Number(id.split(" ")[1]);
read.knobs.forEach((k) => (k.id = `knob ${k.number}`));
read.lamps.forEach((l, i) => (l.id = `lamp ${i}`));
read.sounders.forEach((s, i) => (s.id = `sounder ${i}`));
read.screens.forEach((s) => (s.id = `screen ${s.part}`));
read.meters = [];

let told = [], device = null;
function tell(m) {
  const at = device?.now() ?? 0;
  if (m.is === "show" && m.pixels) told.push({ is: "picture", at, part: m.part, pixels: Buffer.from(m.pixels).toString("base64") });
  else if (m.is === "show" && "amps" in m) told.push({ is: "lamp", at, lamp: number(m.id), amps: m.amps });
  else if (m.is === "show") told.push({ is: "tone", at, sounder: number(m.id), hertz: m.hertz });
  else if (m.is === "line") told.push({ ...m, at, part: part(m.id) });
  else if (m.is === "fault") told.push({ ...m, part: part(m.who) });
  else if (m.is === "left") told.push({ ...m, net: read.tried.find((n) => n.name === m.net).net });
  else told.push({ ...m, at });
}
/** How many times as fast as the clock. */
function play(story, begun = () => {}) {
  const from = performance.now();
  device.begin(story.name);
  begun();
  for (let look = 1; device.now() < story.seconds - 1e-9; look++) device.onward(Math.min(look * STRIDE, story.seconds) - device.now());
  return story.seconds / ((performance.now() - from) / 1000);
}
device = new Own(new WebAssembly.Module(readFileSync(wasm)), read, tell);
const stories = read.stories.map((s) => {
  told = [];
  const pace = play(s);
  return { name: s.name, pace, told, last: Object.fromEntries(device.words) };
});
// Where the time goes, asked while the longest story of the page is played once more.
play(read.stories.reduce((a, b) => (b.seconds > a.seconds ? b : a)), () => device.asked(true));
const most = device.most();
process.stdout.write(JSON.stringify({ stories, reasons: { most, names: device.asked(false) } }));
