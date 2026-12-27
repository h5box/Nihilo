// The machine in a worker: bodies and joints of a few numbers each, as WebAssembly. It keeps pace with the clock on the wall and
// tells the page one row of numbers for each picture, laid out as nh_watch.h in nihilo-motion says. The exports are those of c/live.c.
//
// Where a page gets no worker, it runs this text itself and calls Engine.

"use strict";

const HEAD = 7, LINK = 7, JOINT = 6;
/** Seconds that it goes on at once at the most, and seconds behind the clock that it still makes good. */
const GULP = 0.032;
const PATIENCE = 0.25;
/** Milliseconds between two turns, and between two rows. */
const NAP = 4;
const PICTURE = 12;

class Engine {
  constructor(module, setup, tell) {
    Object.assign(this, { setup, tell });
    let complaints = "";
    const text = (at, size) => new TextDecoder().decode(new Uint8Array(this.x.memory.buffer, at, size));
    this.x = new WebAssembly.Instance(module, {
      page: {
        cry: (at, size) => (complaints += text(at, size)),
        end: (code) => { throw new Error(`ended with ${code}: ${complaints}`); },
      },
    }).exports;
    const wrong = this.x.begin();
    if (wrong) {
      const all = new Uint8Array(this.x.memory.buffer, wrong);
      throw new Error(new TextDecoder().decode(all.slice(0, all.indexOf(0))));
    }
    this.size = this.x.size();
    Object.assign(this, { steps: 0, plan: null, held: null, origin: null, worked: 0, told: 0, from: 0, since: 0 });
  }

  now() { return this.steps * this.setup.step; }

  /** From the beginning, along a plan or at rest. */
  start(name = null) {
    const plan = name === null ? null : this.setup.plans.find((p) => p.name === name);
    this.setup.joints.forEach((j, i) => this.x.place(i, plan?.start[i] ?? j.start));
    this.x.start();
    this.steps = 0;
    this.held = null;
    this.plan = plan && { ...plan, go: plan.go.slice(), stop: plan.stop.slice(), at: 0 };
    this.origin = null;
  }

  /** `goals`: null leaves a joint as it is. */
  go(goals) {
    goals.forEach((g, i) => this.x.goal(i, g ?? NaN));
    this.x.go();
  }

  /** What the plan wants until now. */
  follow() {
    const { plan } = this, now = this.now() + 1e-9;
    while (plan.go.length && plan.go[0][0] <= now) this.go(plan.go.shift()[1]);
    while (plan.stop.length && plan.stop[0][0] <= now) this.x.stop(plan.stop.shift()[1]);
    const { way } = plan;
    if (way.length > 1) {
      while (plan.at < way.length - 2 && way[plan.at + 1][0] <= now) plan.at++;
      const [[t, a], [u, b]] = [way[plan.at], way[plan.at + 1]], share = Math.min(Math.max((now - t) / (u - t), 0), 1);
      a.forEach((x, i) => this.x.lead(i, x + share * (b[i] - x), now < u ? (b[i] - x) / (u - t) : 0));
    }
    if (now >= plan.seconds) {
      this.plan = null;
      this.tell({ is: "done", plan: plan.name });
    }
  }

  /** A spring from the place where somebody holds the machine to where he pulls it. */
  pull() {
    const { link, point, to, most, reach } = this.held;
    const at = new Float32Array(this.x.memory.buffer, this.x.row(), this.size).subarray(HEAD + LINK * link);
    const [w, x, y, z] = [at[3], at[4], at[5], at[6]], [a, b, c] = point;
    const p = [
      at[0] + (1 - 2 * (y * y + z * z)) * a + 2 * (x * y - w * z) * b + 2 * (x * z + w * y) * c,
      at[1] + 2 * (x * y + w * z) * a + (1 - 2 * (x * x + z * z)) * b + 2 * (y * z - w * x) * c,
      at[2] + 2 * (x * z - w * y) * a + 2 * (y * z + w * x) * b + (1 - 2 * (x * x + y * y)) * c,
    ];
    const way = to.map((t, i) => t - p[i]), long = Math.hypot(...way), force = long > 0 ? (Math.min(long / reach, 1) * most) / long : 0;
    this.x.push(link, ...way.map((v) => v * force), ...point);
  }

  hold(held) {
    if (this.held && this.held.link !== held?.link) this.x.push(this.held.link, 0, 0, 0, 0, 0, 0);
    this.held = held;
  }

  /** So many steps, in pieces between which a plan and a hand are looked after. A plan is kept to the step, as `nihilo watch` does. */
  run(steps) {
    while (steps > 0) {
      const n = this.plan ? 1 : Math.min(steps, 4);
      if (this.plan) this.follow();
      if (this.held) this.pull();
      this.x.step(n);
      this.steps += n;
      steps -= n;
    }
  }

  /** Goes on to where the clock is, `now` in milliseconds. */
  keep(now) {
    const { step } = this.setup;
    this.origin ??= now - this.now() * 1000;
    let late = (now - this.origin) / 1000 - this.now();
    if (late > PATIENCE) (this.origin += (late - PATIENCE) * 1000), (late = PATIENCE);
    const steps = Math.floor(Math.min(late, GULP) / step), begun = performance.now();
    if (steps > 0) this.run(steps);
    this.worked += performance.now() - begun;
    if (now - this.told >= PICTURE) (this.told = now), this.show();
    if (now - this.since > 1000) {
      if (this.since) this.tell({ is: "pace", pace: (this.now() - this.from) / ((now - this.since) / 1000), busy: this.worked / (now - this.since) });
      Object.assign(this, { since: now, from: this.now(), worked: 0 });
    }
  }

  show() {
    const beyond = this.setup.joints.map((_, i) => this.x.beyond(i));
    this.tell({ is: "row", row: new Float32Array(this.x.memory.buffer, this.x.row(), this.size).slice(), beyond });
  }

  does(m) {
    switch (m.do) {
      case "start": return this.start(m.plan), (this.since = 0), this.show();
      case "go": return (this.plan = null), this.go(m.goals);
      case "stop": return (this.plan = null), this.x.stop(m.pressed);
      case "hold": return this.hold(m.held);
      case "run": return (this.runs = m.on), (this.origin = null), (this.since = 0);
    }
  }
}

if (typeof WorkerGlobalScope !== "undefined" && self instanceof WorkerGlobalScope) {
  let engine = null, broken = false;
  const tell = (m) => self.postMessage(m, m.row ? [m.row.buffer] : []);
  const guard = (f) => (...a) => {
    if (broken) return;
    try { f(...a); } catch (e) { (broken = true), tell({ is: "broken", why: String(e?.message ?? e) }); }
  };
  const turn = guard(() => {
    if (engine.runs) engine.keep(performance.now());
    setTimeout(turn, NAP);
  });
  self.onmessage = guard(({ data }) => {
    if (data.do !== "begin") return engine.does(data);
    engine = new Engine(new WebAssembly.Module(data.wasm), data.setup, tell);
    engine.runs = true;
    tell({ is: "ready" });
    turn();
  });
}
