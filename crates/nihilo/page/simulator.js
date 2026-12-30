// The simulated device, in a worker: the real firmware on the small form of its circuit, as WebAssembly. It keeps pace
// with the clock on the wall and tells the page what changes: pictures, lamps, tones, words, faults. The requests are
// those of rt/serve.c in nihilo-native, the exports those of rt/web/page.c.
//
// Where a page gets no worker, it runs this text itself and calls Simulator.

"use strict";

/** Seconds of the device between two looks at it, and the most that it does in one go. */
const STRIDE = 0.004;
/** Seconds behind the clock that it still makes good. More is lost: a computer that slept does not have to catch up. */
const PATIENCE = 0.25;
const START = 0, RUN = 1, BEGIN = 2, ACT = 4, HEAR = 16;
const SET = 0, SEND = 3;
const PICO = 1e12;
const unbase = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));

class Simulator {
  /** `setup`: what src/setup.rs has found in the source. `tell` takes messages for the page. */
  constructor(module, setup, tell) {
    this.module = module;
    this.setup = setup;
    this.tell = tell;
    this.wake(25);
  }

  /** The device as it comes out of its box, in air of so many degrees. */
  wake(ambient) {
    let complaints = "";
    const text = (at, size) => new TextDecoder().decode(new Uint8Array(this.x.memory.buffer, at, size));
    const { exports } = new WebAssembly.Instance(this.module, {
      page: {
        cry: (at, size) => (complaints += text(at, size)),
        end: (code) => { throw new Error(`ended with ${code}: ${complaints}`); },
        clock: () => performance.now(),
      },
    });
    this.x = exports;
    this.x.begin();
    this.ask(START, unbase(this.setup.start));
    // Pins at which a tone is made.
    for (const s of this.setup.sounders) for (const pin of s.pins) this.x.listen(pin);
    const story = unbase(this.setup.begin);
    new DataView(story.buffer).setFloat64(8, ambient, true);
    this.ask(BEGIN, story);
    this.seen = { lamps: this.setup.lamps.map(() => -1), tones: this.setup.sounders.map(() => -1), pictures: new Map() };
    this.shown = [...new Set([...this.setup.screens.map((s) => s.part), ...this.setup.lamps.filter((l) => l.param === null).map((l) => l.part)])];
    this.words = new Map();
  }

  /** One question to the simulator; what its answer holds behind the time. */
  ask(what, body = new Uint8Array(0)) {
    const at = this.x.request();
    if (body.length + 5 > this.x.room()) throw new Error(`a request of ${body.length} bytes`);
    new DataView(this.x.memory.buffer).setUint32(at, body.length + 1, true);
    const bytes = new Uint8Array(this.x.memory.buffer);
    bytes[at + 4] = what;
    bytes.set(body, at + 5);
    const size = this.x.turn(), from = this.x.answer(), memory = new Uint8Array(this.x.memory.buffer);
    const answer = memory.slice(from + 13, from + size);
    if (memory[from + 4] !== 0) throw new Error(new TextDecoder().decode(answer) || `answer ${memory[from + 4]}`);
    return answer;
  }

  act(kind, index, value, bytes = new Uint8Array(0)) {
    const v = new DataView(new ArrayBuffer(29 + bytes.length));
    v.setInt32(0, -1, true); // every device, of which there is one
    v.setUint8(4, kind);
    v.setInt32(5, index, true);
    v.setFloat64(9, value, true);
    v.setUint32(25, bytes.length, true);
    new Uint8Array(v.buffer).set(bytes, 29);
    this.ask(ACT, new Uint8Array(v.buffer));
  }
  /** A stimulus, by its number. */
  set(number, value) { this.act(SET, number, value); }
  say(part, text) { this.act(SEND, part, 0, new TextEncoder().encode(text)); }
  /** A step of a story, as src/setup.rs has packed it. */
  deed(act) { this.ask(ACT, unbase(act)); }

  now() { return this.x.now(); }
  run(until) {
    const v = new DataView(new ArrayBuffer(8));
    v.setBigUint64(0, BigInt(Math.round(until * 1e9)) * 1000n, true);
    this.ask(RUN, new Uint8Array(v.buffer));
  }

  /** Tells the page what is different now. */
  look() {
    const { x, seen, setup } = this, at = this.now();
    setup.lamps.forEach((l, i) => {
      if (l.param === null) return;
      const amps = Math.max(x.amps(l.param), 0);
      if (Math.abs(amps - seen.lamps[i]) > 1e-5 + 0.02 * seen.lamps[i]) this.tell({ is: "lamp", at, lamp: i, amps: (seen.lamps[i] = amps) });
    });
    setup.sounders.forEach((s, i) => {
      let hertz = 0, duty = 0;
      // Two pins may drive it from both ends: it is one tone.
      for (const pin of s.pins) { const h = x.hertz(pin); if (h > hertz) (hertz = h), (duty = x.duty()); }
      hertz = Math.round(hertz);
      if (hertz !== seen.tones[i]) this.tell({ is: "tone", at, sounder: i, hertz: (seen.tones[i] = hertz), duty });
    });
    for (const part of this.shown) {
      const from = x.picture(part);
      if (!from) continue;
      const [wide, high, colours] = [x.wide(), x.high(), x.colours()], now = new Uint8Array(x.memory.buffer, from, wide * high * colours), was = seen.pictures.get(part);
      if (was && was.length === now.length && now.every((p, i) => p === was[i])) continue;
      seen.pictures.set(part, now.slice());
      this.tell({ is: "picture", at, part, wide, high, colours, pixels: seen.pictures.get(part) });
    }
    // Only the first time counts: what the device is afterwards goes back to it.
    const net = seen.left ? -1 : x.beyond();
    if (net >= 0) (seen.left = true), this.tell({ is: "left", at, net, taken: !!x.beyond_taken(), number: x.beyond_number() });
    this.listen();
  }

  /** What has been written, and what has gone wrong. */
  listen() {
    const answer = this.ask(HEAR), v = new DataView(answer.buffer), text = (at, size) => new TextDecoder().decode(answer.subarray(at, at + size));
    let at = 8;
    for (let lines = v.getBigUint64(0, true); lines > 0n; lines--) {
      const size = v.getUint32(at + 16, true), part = v.getUint32(at + 8, true), fault = v.getUint32(at + 12, true) !== 0;
      this.tell({ is: fault ? "fault" : "note", at: Number(v.getBigUint64(at, true)) / PICO, part, text: text(at + 20, size) });
      at += 20 + size;
    }
    at += 8;
    for (let part = 0; at < answer.length; part++) {
      const size = v.getUint32(at, true);
      if (size) {
        const lines = ((this.words.get(part) ?? "") + text(at + 4, size)).split("\n");
        this.words.set(part, lines.pop());
        for (const line of lines) this.tell({ is: "line", at: this.now(), part, line: line.replace(/\r$/, "") });
      }
      at += 4 + size;
    }
  }

  /** What takes the time: shares of the parts, largest first. -1 is the circuit, with the part that switches it most. */
  most() {
    const { pins } = this.setup, all = [];
    let [pin, edges] = [0, 0];
    for (let i = 0; i < pins.at(-1); i++) if (this.x.edges(i) > edges) [pin, edges] = [i, this.x.edges(i)];
    const driver = edges ? pins.findIndex((n) => n > pin) - 1 : -1;
    for (let part = -1; part < this.setup.parts.length; part++) all.push({ part, spent: this.x.spent(part) });
    const whole = all.reduce((n, a) => n + a.spent, 0) || 1;
    return all.sort((a, b) => b.spent - a.spent).slice(0, 3).map((a) => ({ part: a.part, share: a.spent / whole, ...(a.part < 0 && driver >= 0 && { driver }) }));
  }
}
