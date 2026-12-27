// The simulated device, in a worker: the real firmware on the small form of its circuit, as WebAssembly. It keeps pace
// with the clock on the wall and tells the page what changes: pictures, lamps, tones, words, faults. The requests are
// those of rt/serve.c in nihilo-native, the exports those of rt/web/page.c.
//
// Where a page gets no worker, it runs this text itself and calls Simulator.

"use strict";

/** Seconds of the device between two looks at it, and the most that it does in one go. */
const STRIDE = 0.004;
const GULP = 0.05;
/** Seconds behind the clock that it still makes good. More is lost: a computer that slept does not have to catch up. */
const PATIENCE = 0.25;
/** Milliseconds between two turns. */
const NAP = 4;
const START = 0, RUN = 1, BEGIN = 2, ACT = 4, HEAR = 16;
const SET = 0, SEND = 3;
const PICO = 1e12;
/** Share of the clock below which it is slow, and seconds for which it looks for the reason. */
const SLOW = 0.97;
const SEARCH = 1.2;

const unbase = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));

class Simulator {
  /** `setup`: what src/demo.rs has found in the source. `tell` takes messages for the page. */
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
    this.origin = null;
    this.worked = 0;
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
  /** A step of a story, as src/demo.rs has packed it. */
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

  /** Goes on to where the clock is. `clock`: seconds. Returns how far behind it stays. */
  keep(clock) {
    const begun = performance.now();
    this.origin ??= clock - this.now();
    let behind = clock - this.origin - this.now();
    if (behind > PATIENCE) {
      this.origin += behind - PATIENCE;
      this.lost = (this.lost ?? 0) + behind - PATIENCE;
      behind = PATIENCE;
    }
    // It lets go in time: whoever presses something must not wait for what is still to come.
    for (let left = Math.min(behind, GULP); left > 1e-4 && performance.now() - begun < 60; left -= STRIDE) {
      this.run(this.now() + Math.min(left, STRIDE));
      this.look();
    }
    this.worked += performance.now() - begun;
    return Math.max(behind - GULP, 0);
  }

  /** What takes the time: shares of the parts, largest first; -1 is the circuit, and of that the pin that is driven most. */
  reasons() {
    const { x, setup } = this, all = [];
    for (let part = -1; part < setup.parts.length; part++) all.push({ part, spent: x.spent(part) });
    const whole = all.reduce((n, a) => n + a.spent, 0) || 1;
    let [pin, edges] = [0, 0];
    for (let i = 0; i < setup.pins.at(-1); i++) if (x.edges(i) > edges) [pin, edges] = [i, x.edges(i)];
    const most = all.sort((a, b) => b.spent - a.spent).slice(0, 3).map((a) => ({ part: a.part, share: a.spent / whole }));
    return { most, driver: edges ? setup.pins.findIndex((n) => n > pin) - 1 : -1 };
  }

  /** A story from its beginning to its end, as fast as it goes: for the test, and for whoever wants to know the pace. */
  play(story) {
    this.wake(story.ambient);
    const deeds = story.steps.slice(), begun = performance.now();
    for (let look = 1, end = false; !end; look++) {
      end = look * STRIDE >= story.seconds - 1e-9;
      const at = end ? story.seconds : look * STRIDE;
      while (deeds.length && deeds[0].at <= at) {
        const deed = deeds.shift();
        if (deed.at > this.now()) this.run(deed.at);
        this.deed(deed.act);
      }
      this.run(at);
      this.look();
    }
    return story.seconds / ((performance.now() - begun) / 1000);
  }
}

if (typeof WorkerGlobalScope !== "undefined" && self instanceof WorkerGlobalScope) {
  const tell = (message) => self.postMessage(message);
  let device = null, runs = true, told = 0, from = 0, latest = 0, searching = 0;
  const guard = (f) => (...a) => {
    try {
      return f(...a);
    } catch (e) {
      runs = false;
      tell({ is: "broken", why: String(e?.message ?? e) });
    }
  };
  const anew = () => ([told, from, latest, device.worked, device.lost] = [performance.now() / 1000, device.now(), 0, 0, 0]);
  const turn = guard(() => {
    if (!runs || !device) return;
    const now = performance.now() / 1000;
    latest = Math.max(latest, device.keep(now));
    if (now - told > 1) {
      // How fast it was by the clock, and how much of the time it had to work for that.
      const pace = (device.now() - from) / (now - told), busy = device.worked / 1000 / (now - told);
      tell({ is: "pace", at: device.now(), pace, busy, behind: latest });
      if (searching && now > searching) {
        tell({ is: "slow", ...device.reasons() });
        device.x.clocked(false);
        searching = 0;
      } else if (!searching && pace < SLOW && busy > 0.9) {
        device.x.clocked(true);
        searching = now + SEARCH;
      }
      anew();
    }
    setTimeout(turn, NAP);
  });
  const does = {
    start({ wasm, setup }) {
      device = new Simulator(new WebAssembly.Module(wasm), setup, tell);
      anew();
      tell({ is: "ready" });
      turn();
    },
    // Not at the time of the last turn, but now: a press has no turn to wait for.
    set({ number, value }) { if (runs) device.keep(performance.now() / 1000); device.set(number, value); },
    say({ part, text }) { device.say(part, text); },
    deed({ act }) { device.deed(act); },
    wake({ ambient }) { device.wake(ambient); searching = 0; anew(); tell({ is: "awake" }); },
    run({ on }) {
      if (runs === on) return;
      runs = on;
      device.origin = null;
      if (on) anew(), turn();
    },
  };
  self.onmessage = guard(({ data }) => does[data.do](data));
}
