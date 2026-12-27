// Plays the stories of a page with the program of the page: play.mjs SIMULATOR.js SETUP.json MODULE.wasm > told.json
import { readFileSync } from "node:fs";

const [code, setup, wasm] = process.argv.slice(2);
const Simulator = new Function(`${readFileSync(code, "utf8")}\nreturn Simulator;`)();
let told = [];
const tell = (m) => told.push(m.pixels ? { ...m, pixels: Buffer.from(m.pixels).toString("base64") } : m);
const read = JSON.parse(readFileSync(setup, "utf8")), device = new Simulator(new WebAssembly.Module(readFileSync(wasm)), read, tell);
const stories = read.stories.map((s) => {
  told = [];
  const pace = device.play(s), last = Object.fromEntries(device.words);
  return { name: s.name, pace, told, last };
});
// Where the time goes, asked while the longest story of the page is played once more.
const longest = read.stories.reduce((a, b) => (b.seconds > a.seconds ? b : a));
const wake = device.wake.bind(device);
device.wake = (ambient) => (wake(ambient), device.x.clocked(true));
told = [];
device.play(longest);
process.stdout.write(JSON.stringify({ stories, reasons: device.reasons() }));
