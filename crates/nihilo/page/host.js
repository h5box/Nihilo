
// What the page computes itself, behind one face for a device and for a machine. In the text of
// the worker stand simulator.js and device.js or engine.js and machine.js, and then this. A run has
//   now()             seconds since it began
//   onward(seconds)   goes on by so many at the most
//   row()             the numbers of `what.readings` in their order, and the places of the links, or null
//   does(message)     what somebody does to it, by the ids of the description
//   asked(on)         if it can tell where its time goes: begins to look, and ends with the names of what takes the most
// and tells `{ is: "row" | "set" | "show" | "line" | "fault" | "marks" | "done" | "left" }`.

/** Share of the pace that somebody wants below which it is slow. */
const SLOW = 0.97;

/** Keeps a run at the pace of the clock, or at a share of it, and tells the page a row for each picture. */
class Host {
  constructor(run, tell) { Object.assign(this, { run, tell, rate: 1, runs: false, last: null, debt: 0, told: 0, since: 0, from: 0, worked: 0, asks: false }); }
  /** `now` in milliseconds. */
  keep(now) {
    const passed = this.last === null ? 0 : (now - this.last) / 1000;
    this.last = now;
    if (!this.runs) return;
    this.debt = Math.min(this.debt + passed * this.rate, PATIENCE);
    const begun = performance.now();
    // It lets go in time: whoever presses something must not wait for what is still to come.
    while (this.debt > 1e-4 && performance.now() - begun < 40) { const step = Math.min(this.debt, 0.008); this.run.onward(step); this.debt -= step; }
    this.worked += performance.now() - begun;
    if (now - this.told >= 14) (this.told = now), this.row();
    if (now - this.since < 1000) return;
    if (this.since) this.paced((now - this.since) / 1000);
    Object.assign(this, { since: now, from: this.run.now(), worked: 0 });
  }
  /** How fast it was for so many seconds. One that is slower than the clock and does nothing else is asked for a second where its time goes. */
  paced(seconds) {
    const { run, asks } = this, went = run.now() - this.from, pace = went / seconds / this.rate, busy = this.worked / 1000 / seconds;
    this.tell({ is: "pace", pace, busy, speed: went / (this.worked / 1000), most: asks ? run.asked(false) : undefined });
    this.asks = !asks && !!run.asked && pace < SLOW && busy > 0.9;
    if (this.asks) run.asked(true);
  }
  /** All of `deeds` at their moments, and on to `until`. The page hears where each control stands then. */
  redo({ scenario, deeds, until, run }) {
    this.number = run;
    this.run.does({ do: "begin", scenario });
    for (const { at, message } of [...deeds, { at: until }]) {
      while (this.run.now() < at - 1e-9) this.run.onward(Math.min(at - this.run.now(), 0.05));
      if (message) this.run.does(message);
      if (message?.do === "set") this.tell({ is: "set", id: message.id, value: message.value });
    }
    [this.debt, this.last, this.since] = [0, null, 0];
    this.row();
  }
  row() { const { values, poses } = this.run.row(); this.tell({ is: "row", run: this.number, at: this.run.now(), values, poses }); }
  does(m) {
    if (m.do === "run") return (this.runs = m.on), (this.last = null), (this.since = 0);
    if (m.do === "rate") return (this.rate = m.rate), (this.since = 0);
    if (m.do === "redo") return this.redo(m);
    if (this.runs) this.keep(performance.now());
    this.run.does(m);
    if (m.do === "begin") (this.number = m.run), (this.debt = 0), (this.since = 0);
    if (!this.runs || m.do === "begin") this.row();
  }
}

const hosted = (module, setup, tell) => new Host(new Own(module, setup, tell), tell);

if (typeof WorkerGlobalScope !== "undefined" && self instanceof WorkerGlobalScope) {
  let host = null, broken = false;
  const tell = (m) => self.postMessage(m, m.is === "row" ? [m.values.buffer, ...(m.poses ? [m.poses.buffer] : [])] : []);
  const guard = (f) => (...a) => {
    if (broken) return;
    try { f(...a); } catch (e) { (broken = true), tell({ is: "broken", why: String(e?.message ?? e) }); }
  };
  const turn = guard(() => { host.keep(performance.now()); setTimeout(turn, 4); });
  self.onmessage = guard(({ data }) => {
    if (data.do !== "wake") return host.does(data);
    host = hosted(new WebAssembly.Module(data.wasm), data.setup, tell);
    tell({ is: "ready" });
    turn();
  });
}
