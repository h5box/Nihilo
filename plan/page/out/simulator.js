// The simulated device, in a worker: the real firmware on a simulated circuit, compiled to WebAssembly. It keeps pace
// with the clock on the wall and tells the page what changes: the picture on the display, the lamp, the tone, the words
// on the serial line. src/page.c says what the exports do; the messages are those of rt/serve.c.
//
// Where a page gets no worker, it loads this file as a script and calls Simulator by itself.

"use strict";

/** Seconds between two looks at the device, and the most that it does in one go. */
const STRIDE = 0.004;
const GULP = 0.05;
/** Seconds behind the clock that it still makes good. More is lost: a computer that slept does not have to catch up. */
const PATIENCE = 0.25;
/** Milliseconds between two turns. */
const NAP = 4;
const PIXELS = 128 * 64;
/** Requests and actions of rt/serve.c and rt/core.h. */
const START = 0, RUN = 1, BEGIN = 2, ACT = 4, HEAR = 16;
const SET = 0, SEND = 3;
/** Seconds, 46 days: nobody keeps a page open for longer. */
const FOREVER = 4e6;

class Simulator {
  /** `setup` is sentinel.json. `tell` takes messages for the page. */
  constructor(module, setup, tell) {
    this.setup = setup;
    this.tell = tell;
    this.words = "";
    this.complaints = "";
    const cry = (at, size) => (this.complaints += this.text(at, size));
    const none = () => 0;
    const { exports } = new WebAssembly.Instance(module, {
      page: { cry, end: (code) => { throw new Error(`ended with ${code}: ${this.complaints}`); } },
      // The C library wants these. Nothing of a system is behind them.
      wasi_snapshot_preview1: { fd_close: none, fd_seek: none, fd_write: (_, list, count, written) => this.print(list, count, written),
        proc_exit: (code) => { throw new Error(`ended with ${code}: ${this.complaints}`); } },
    });
    this.x = exports;
    this.x._initialize();
    this.x.begin();
    this.ask(START, Uint8Array.from(atob(setup.start), (c) => c.charCodeAt(0)));
    const story = new DataView(new ArrayBuffer(48));
    story.setBigUint64(0, BigInt(FOREVER) * 1000000000000n, true);
    story.setFloat64(8, 25, true);
    this.ask(BEGIN, new Uint8Array(story.buffer));

    const part = (path) => this.x.part(this.name(path));
    const knob = ([path, number]) => this.x.first_knob(part(path)) + number;
    this.knobs = Object.fromEntries(Object.entries(setup.knobs).map(([name, all]) => [name, all.map((k) => [knob(k), k[2] ?? 1])]));
    this.display = part(setup.display);
    this.lamp = this.x.first_param(part(setup.lamp));
    this.sound = this.x.net(this.x.pin(part(setup.sound[0]), this.name(setup.sound[1])));
    this.terminal = part(setup.terminal);
    this.seen = { amps: -1, hertz: -1, picture: null };
    this.origin = null;
    this.worked = 0;
  }

  text(at, size) {
    return new TextDecoder().decode(new Uint8Array(this.x.memory.buffer, at, size));
  }

  print(list, count, written) {
    const v = new DataView(this.x.memory.buffer);
    let all = 0;
    for (let i = 0; i < count; i++) {
      const size = v.getUint32(list + 8 * i + 4, true);
      this.complaints = (this.complaints + this.text(v.getUint32(list + 8 * i, true), size)).slice(-400);
      all += size;
    }
    v.setUint32(written, all, true);
    return 0;
  }

  /** A text for an export, behind the longest request that this page makes. */
  name(text) {
    const at = this.x.request() + 60000;
    new Uint8Array(this.x.memory.buffer).set([...new TextEncoder().encode(text), 0], at);
    return at;
  }

  /** One question to the simulator; what its answer holds behind the time. */
  ask(what, body = new Uint8Array(0)) {
    const at = this.x.request(), memory = () => new Uint8Array(this.x.memory.buffer);
    new DataView(this.x.memory.buffer).setUint32(at, body.length + 1, true);
    memory()[at + 4] = what;
    memory().set(body, at + 5);
    const size = this.x.turn(), from = this.x.answer();
    const answer = memory().slice(from + 13, from + size);
    if (memory()[from + 4] !== 0) throw new Error(new TextDecoder().decode(answer));
    return answer;
  }

  act(kind, index, value, bytes = new Uint8Array(0)) {
    const v = new DataView(new ArrayBuffer(29 + bytes.length));
    v.setInt32(0, 0, true); // the only device
    v.setUint8(4, kind);
    v.setInt32(5, index, true);
    v.setFloat64(9, value, true);
    v.setUint32(25, bytes.length, true);
    new Uint8Array(v.buffer).set(bytes, 29);
    this.ask(ACT, new Uint8Array(v.buffer));
  }

  /** What the page asks for: a stimulus by the name that sentinel.json gives it, or words for the serial line. */
  set(name, value) {
    for (const [index, scale] of this.knobs[name]) this.act(SET, index, value * scale);
  }
  say(text) {
    this.act(SEND, this.terminal, 0, new TextEncoder().encode(text));
  }

  run(until) {
    const v = new DataView(new ArrayBuffer(8));
    v.setBigUint64(0, BigInt(Math.round(until * 1e6)) * 1000000n, true);
    this.ask(RUN, new Uint8Array(v.buffer));
  }

  /** Tells the page what is different now. */
  look() {
    const { x, seen } = this, at = x.now();
    const amps = x.amps(this.lamp), hertz = Math.round(x.hertz(this.sound));
    if (Math.abs(amps - seen.amps) > 1e-6) this.tell({ is: "lamp", at, amps: seen.amps = amps });
    if (hertz !== seen.hertz) this.tell({ is: "tone", at, hertz: seen.hertz = hertz, duty: x.duty() });
    const from = x.picture(this.display);
    if (from) {
      const now = new Uint8Array(x.memory.buffer, from, PIXELS), was = seen.picture;
      if (!was || now.some((p, i) => p !== was[i])) this.tell({ is: "picture", at, pixels: (seen.picture = now.slice()) });
    }
    this.listen();
  }

  /** Complete lines that the device has written. */
  listen() {
    const answer = this.ask(HEAR), v = new DataView(answer.buffer);
    let at = 8;
    for (let lines = v.getBigUint64(0, true); lines > 0n; lines--) at += 20 + v.getUint32(at + 16, true);
    for (at += 8; at < answer.length; ) {
      const size = v.getUint32(at, true);
      this.words += new TextDecoder().decode(answer.subarray(at + 4, at + 4 + size));
      at += 4 + size;
    }
    const lines = this.words.split("\n");
    this.words = lines.pop();
    for (const line of lines) this.tell({ is: "line", at: this.x.now(), line });
  }

  /** Goes on to where the clock is. `clock`: seconds. */
  keep(clock) {
    const begun = performance.now();
    this.origin ??= clock - this.x.now();
    let behind = clock - this.origin - this.x.now();
    if (behind > PATIENCE) {
      this.origin += behind - PATIENCE;
      behind = PATIENCE;
    }
    for (let left = Math.min(behind, GULP); left > 1e-4; left -= STRIDE) {
      this.run(this.x.now() + Math.min(left, STRIDE));
      this.look();
    }
    this.worked += performance.now() - begun;
    return Math.max(behind - GULP, 0);
  }
}

if (typeof WorkerGlobalScope !== "undefined" && self instanceof WorkerGlobalScope) {
  const tell = (message) => self.postMessage(message);
  let device = null, runs = true, told = 0, latest = 0;
  const guard = (f) => (...a) => {
    try {
      return f(...a);
    } catch (e) {
      runs = false;
      tell({ is: "broken", why: String(e?.message ?? e) });
    }
  };
  const turn = guard(() => {
    if (!runs || !device) return;
    const now = performance.now() / 1000;
    latest = Math.max(latest, device.keep(now));
    if (now - told > 1) {
      // Milliseconds of work for a second of the device, and how far it was behind at most: for the test.
      tell({ is: "pace", at: device.x.now(), work: device.worked / (now - told), behind: latest });
      [told, latest, device.worked] = [now, 0, 0];
    }
    setTimeout(turn, NAP);
  });
  self.onmessage = guard(({ data }) => {
    if (data.do === "start") {
      device = new Simulator(new WebAssembly.Module(data.wasm), data.setup, tell);
      told = performance.now() / 1000;
      tell({ is: "ready" });
      turn();
    } else if (data.do === "set") {
      // Not at the time of the last turn, but now: a press has no turn to wait for.
      if (runs) device.keep(performance.now() / 1000);
      device.set(data.name, data.value);
    } else if (data.do === "say") device.say(data.text);
    else if (data.do === "run" && runs !== data.on) {
      runs = data.on;
      device.origin = null;
      if (runs) turn();
    }
  });
}
