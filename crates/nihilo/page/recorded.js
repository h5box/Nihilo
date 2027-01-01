// A run of the full simulation that is over: a source of numbers as sources.js describes it. It can be played, held, and looked at at any moment,
// and nobody can do anything to it.

import { posed } from "./poses.js";
import { Recording, after, isDark, picture } from "./recording.js";

/** The value of a control from `at` on; `back`: as long as somebody has it, and then it is as before. */
function turns(events) {
  const out = [];
  for (const e of events) {
    if (e.set === undefined) continue;
    const was = out.filter((x) => x.id === e.set).at(-1)?.value ?? null;
    out.push({ at: e.at, id: e.set, value: e.value });
    if (e.hold !== undefined) out.push({ at: e.at + e.hold, id: e.set, value: was });
  }
  return out.sort((a, b) => a.at - b.at);
}

export class RecordedSource {
  /** `runs`: gives the block of that name. */
  constructor(hear, { runs, what, scene }) { Object.assign(this, { hear, runs, what, scene, at: 0, rate: 1, on: false, last: null, run: null }); }
  async open() {
    const { things: more = [], curves } = this.runs(), things = [...this.what().things, ...more], kinds = ["curve", "sound", "stop"], known = new Map(things.filter((x) => x.kind === "curve").map((x) => [x.id, x]));
    this.curves = curves.map((c) => ({ ...known.get(c.id), ...c }));
    // A machine has more that says something than its page knows by itself.
    this.things = [...things.filter((x) => !kinds.includes(x.kind)), ...this.curves];
    const said = new Set(this.things.map((x) => x.id));
    for (const c of this.runs().runs.flatMap((r) => r.consoles)) if (!said.has(c.id)) said.add(c.id), this.things.push({ id: c.id, kind: "terminal", of: c.id, main: true });
    const scenarios = this.runs().runs.map(({ name, of, device, seconds, passed }) => ({ name, of, device, seconds, passed }));
    this.hear({ is: "there", things: this.things, scenarios, can: ["begin", "run", "rate", "seek"] });
  }
  async again() { await this.open(), this.run && this.begin(this.run.name, false); }
  close() { this.on = false; }

  do(m) {
    switch (m.do) {
      case "begin": return this.begin(m.scenario);
      case "seek": return (this.at = Math.min(Math.max(m.at, 0), this.run?.seconds ?? 0)), this.look();
      case "rate": return void (this.rate = m.rate);
      case "run": return this.goes(m.on);
    }
  }
  begin(name, first = true) {
    const { runs } = this.runs();
    this.run = runs.find((r) => r.name === name) ?? runs[0];
    if (!this.run) return;
    this.recording = new Recording(this.run, this.curves);
    this.turns = turns(this.run.events);
    // Its angle is also what turns the link.
    this.shown = new Map();
    this.hear({ is: "recording", recording: this.recording, scenario: this.run.name });
    const moves = this.recording.moves.length > 0;
    if (first) this.at = moves ? 0 : this.telling();
    this.look();
    const goes = first && moves && !matchMedia("(prefers-reduced-motion: reduce)").matches;
    // Whoever hears it has another source in mind, which may have run.
    goes === this.on ? this.hear({ is: "goes", on: goes }) : this.goes(goes);
  }
  /** Where a run is shown first: at its end or, when everything is dark by then, where one picture or light was to be seen the longest. */
  telling() {
    const { shows, lights, seconds } = this.run, spans = (at, lit) => at.map((from, i) => ({ from, to: at[i + 1] ?? Infinity, lit: lit(i) })).filter((x) => x.lit);
    const seen = [...shows.flatMap((film) => spans(film.at, (i) => !isDark(film, i))), ...lights.flatMap((l) => spans(l.at, (i) => l.colours[i].some((v) => v > 0)))];
    if (!seen.length || seen.some((x) => x.to === Infinity)) return seconds;
    return seen.reduce((a, b) => (b.to - b.from > a.to - a.from ? b : a)).from;
  }

  goes(on) {
    if (!this.run || on === this.on) return;
    if (on && this.at >= this.run.seconds) this.at = 0;
    (this.on = on), (this.last = null);
    this.hear({ is: "goes", on });
    if (on) requestAnimationFrame((t) => this.turn(t));
  }
  turn(now) {
    if (!this.on) return;
    if (this.last !== null) this.at = Math.min(this.at + Math.min((now - this.last) / 1000, 0.25) * this.rate, this.run.seconds);
    this.last = now;
    this.look();
    this.at >= this.run.seconds ? this.goes(false) : requestAnimationFrame((t) => this.turn(t));
  }

  /** Tells `f` when what stands there at this moment is another than before. */
  other(key, value, f) { if (this.shown.get(key) !== value) this.shown.set(key, value), f(); }
  /** Everything as it was at this moment. */
  look() {
    const { run, recording: r, at } = this;
    if (!run) return;
    const stands = new Map(), usual = new Map(this.things.map((x) => [x.id, x.value]));
    for (const t of this.turns) stands.set(t.id, (t.at <= at + 1e-9 ? t.value : stands.get(t.id)) ?? usual.get(t.id));
    for (const [id, value] of stands) this.other(`set ${id}`, value, () => this.hear({ is: "set", id, value }));
    const k = (list) => Math.max(after(list, at + 1e-9) - 1, 0);
    for (const s of run.shows) this.other(`show ${s.id}`, k(s.at), () => this.hear({ is: "show", id: s.id, wide: s.width, high: s.height, colours: s.bits === 24 ? 3 : 1, pixels: picture(s, k(s.at)) }));
    for (const l of run.lights) this.other(`light ${l.id}`, k(l.at), () => this.hear({ is: "show", id: l.id, wide: 1, high: 1, colours: 3, pixels: Uint8Array.from(l.colours[k(l.at)]) }));
    for (const c of run.consoles) {
      const lines = (c.lines ??= c.text.split("\n").map((l) => l.replace(/\r$/, ""))), n = c.at ? after(c.at, at + 1e-9) : lines.length;
      this.other(`lines ${c.id}`, n, () => this.hear({ is: "lines", id: c.id, lines: lines.slice(Math.max(n - 2000, 0), n) }));
    }
    const faults = run.log.filter((l) => l.at <= at + 1e-9);
    this.other("faults", faults.length, () => this.hear({ is: "faults", all: faults.map((l) => ({ is: "fault", at: l.at, who: l.part, text: l.text })) }));
    this.hear({ is: "row", at, values: Float32Array.from(r.traces, (_, i) => r.value(i, at)), poses: this.poses(), walk: this.walk() });
  }
  /** Where the machine is on its way, evened out over a second: a step to the side is no way. Null for one that stays. */
  walk() {
    const { at, scene, run, recording: { moves } } = this, [first] = scene().links, free = first?.moves === "Free" && first.name;
    const of = free && [0, 1].map((k) => moves.find((m) => m.link === free && m.value === k)?.of);
    if (!free || !moves.length) return null;
    const reach = Math.min(0.5, at, run.seconds - at), moments = [-4, -3, -2, -1, 0, 1, 2, 3, 4].map((i) => at + (i * reach) / 4);
    return of.map((track) => moments.reduce((sum, t) => sum + (track?.at(t)?.[0] ?? 0), 0) / moments.length);
  }
  poses() {
    const { recording: { moves }, at } = this, { links } = this.scene(), turned = new Map(), free = new Map(), places = new Map(links.map((l, i) => [l.name, i]));
    if (!moves.length) return null;
    for (const m of moves) {
      const v = m.of.at(at)?.[0] ?? 0, link = places.get(m.link);
      if (links[link]?.moves !== "Free") { turned.set(link, v); continue; }
      if (!free.has(link)) free.set(link, [0, 0, 0, 1, 0, 0, 0]);
      free.get(link)[m.value] = v;
    }
    const pose = (v) => { const long = Math.hypot(...v.slice(3)); return { at: v.slice(0, 3), turn: v.slice(3).map((x) => x / long) }; };
    return posed(links, turned, new Map([...free].map(([link, v]) => [link, pose(v)])));
  }
}
