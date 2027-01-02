// The device in full, simulated by `nihilo dev`: a source of numbers as sources.js describes it, by the messages of docs/DEV.md.

import { posed } from "./poses.js";
import { t } from "./kit/words.js";

/** Seconds between two rows, and between two pictures of a display. */
const ROWS = 0.02, SHOWS = 0.05;
/** Pictures of a camera in a simulated second: each is drawn by the processor that also simulates. */
const SIGHTS = 5;
const HEAD = 16, PICTURE_HEAD = 20;
/** Of the messages that this page understands: another one is told of, and nothing of it is taken for something else. */
export const PROTOCOL = 1;

/** Milliseconds until a connection that is lost is tried once more: twice as many after each try, up to the most. */
const SOON = 500, MOST = 8000;
/** Does it then, and at once when somebody looks at the page again: a phone closes the connections of a page that nobody sees. Returns how to forget it. */
export function later(tries, go) {
  const forget = () => (clearTimeout(timer), document.removeEventListener("visibilitychange", now)), now = () => document.hidden || (forget(), go());
  const timer = setTimeout(now, Math.min(SOON * 2 ** tries, MOST));
  document.addEventListener("visibilitychange", now);
  return forget;
}

const hex = (text) => [...new TextEncoder().encode(text)].map((b) => b.toString(16).padStart(2, "0")).join("");
const bytes = (text) => Uint8Array.from(text.match(/../g) ?? [], (b) => parseInt(b, 16));

/** The answer to whatever is asked while there is no connection. That there is none the page says by itself. */
const CUT = { error: [] };

export class WireSource {
  /** `at`: the address of the wire. `what` and `scene` give the blocks of the page as they are now. */
  constructor(hear, { at, what, scene }) { Object.assign(this, { hear, at, what, scene, waiting: new Map(), count: 0, mine: new Map(), sights: new Map(), looking: new Set(), over: false, words: new Map(), stops: [], joints: [], goals: null, later: null, rows: null, shows: null, held: null, last: null, hello: null, tries: 0, forget: null, until: 0 }); }

  /** Until the connection stands, however long that takes; when it breaks it is made again. */
  open() {
    return new Promise((done, not) => this.joins(done, not));
  }
  joins(done, not) {
    const wire = (this.wire = new WebSocket(this.at()));
    wire.binaryType = "arraybuffer";
    wire.onmessage = ({ data }) => {
      if (typeof data !== "string") return this.numbers(new DataView(data));
      const said = JSON.parse(data);
      if (said.protocol) return said.protocol === PROTOCOL ? this.begun(said).then(done, not) : (this.close(), not(new Error(t("other_protocol", { ours: PROTOCOL, theirs: said.protocol }))));
      if (said.told) return this.told(said);
      this.waiting.get(said.id)?.(said);
      this.waiting.delete(said.id);
    };
    wire.onclose = () => {
      if (this.wire !== wire) return;
      this.hear({ is: "cut", yes: true });
      // Of what has been asked for nobody will ever say anything.
      for (const answer of this.waiting.values()) answer(CUT);
      this.waiting.clear();
      this.forget = later(this.tries++, () => this.joins(done, not));
    };
  }
  close() { const { wire } = this; (this.wire = null), this.forget?.(), wire?.close(); }
  /** The device follows the source by itself; only its curves have to be asked for again. */
  async again() { if (this.hello) await this.asks(); }
  fails(said) { if (said.error?.length) this.hear({ is: "fault", who: "nihilo dev", text: said.error.map((e) => e.message).join("; ") }); }

  ask(request) {
    if (this.wire?.readyState !== 1) return Promise.resolve(CUT);
    return new Promise((done) => { const id = ++this.count; this.waiting.set(id, done), this.wire.send(JSON.stringify({ ...request, id })); });
  }
  async begun(hello) {
    // Rows and pictures are counted for each guest, and this is a new one.
    (this.tries = 0), (this.rows = this.shows = null), this.sights.clear();
    this.hear({ is: "cut", yes: false });
    // Meanwhile somebody may have let everything begin anew.
    if (hello.seconds < this.until) this.hear({ is: "back", at: hello.seconds, scenario: hello.plays?.scenario ?? null });
    this.knows(hello);
    await this.ask({ do: "listen" });
    await this.asks();
    this.paced(hello.rate);
    this.stands(hello.world);
  }

  knows(hello) {
    this.hello = { ...hello, you: hello.you ?? this.hello.you };
    this.hear({ is: "there", things: hello.things ?? [], scenarios: hello.scenarios ?? [], can: (hello.can ?? []).includes("go") ? ["joint"] : [] });
    this.hear({ is: "cameras", all: hello.cameras ?? {} });
    this.stops = (hello.things ?? []).filter((x) => x.kind === "stop" && x.presses).map((x) => x.presses);
  }
  /** Asks for all that the page has curves for and the wire can tell. One after the other: what was asked for in between would never be ended. */
  asks() { return (this.asking = (this.asking ?? Promise.resolve()).catch(() => {}).then(() => this.takes()).catch((e) => { if (this.wire?.readyState === 1) throw e; })); }
  async takes() {
    const all = this.hello.things ?? [], there = new Set(all.filter((x) => x.kind === "curve").map((x) => x.id)), things = this.what().things, of = (kind) => things.filter((x) => x.kind === kind);
    const curves = of("curve"), lamps = of("lamp").filter((x) => there.has(`light ${x.id}`)), sounds = of("sound").filter((x) => there.has(`sound ${x.id}`)), links = this.scene().links;
    // A lamp with a chip of its own is a picture of one pixel.
    const displays = [...of("display"), ...of("lamp").filter((x) => !lamps.includes(x))].filter((x) => all.some((y) => y.id === x.id));
    const wanted = curves.map((c, i) => [c.id, { curve: i }]).filter(([id]) => there.has(id));
    for (const x of lamps) wanted.push([`light ${x.id}`, { lamp: x.id }]);
    for (const x of sounds) wanted.push([`sound ${x.id}`, { sound: x.id }]);
    // Links that hang on nothing: the base of a machine that walks, and what is loose around any.
    links.forEach((l, i) => {
      const id = [`place ${l.name}`, "base"].find((id) => there.has(id));
      if (l.moves === "Free" && id) wanted.push([id, { free: i }]);
    });
    const old = [this.rows, this.shows];
    this.rows = this.shows = null;
    for (const o of old) if (o) this.ask({ do: "stop", rows: o.number });
    if (wanted.length) {
      const { rows } = await this.asked({ do: "rows", of: wanted.map(([id]) => id), every: ROWS, now: true });
      this.rows = { number: rows, goes: wanted.map(([, to]) => to), count: curves.length };
    }
    if (displays.length) {
      // The server counts both kinds as rows.
      const { rows } = await this.asked({ do: "shows", of: displays.map((x) => x.id), every: SHOWS });
      this.shows = { number: rows, ids: displays.map((x) => x.id) };
    }
    for (const number of this.sights.keys()) this.ask({ do: "stop", rows: number });
    this.sights.clear();
    for (const id of this.looking) await this.looks(id);
    // Which joint turns which link: its angle is among the curves.
    const at = new Map(this.what().tree.filter((n) => n.at?.link !== undefined).map((n) => [n.id, n.at.link]));
    this.joints = of("joint").map((j) => ({ id: j.id, link: at.get(j.of), curve: curves.findIndex((c) => c.id === `${j.slides ? "position" : "angle"} ${j.id}`) })).filter((j) => j.link !== undefined && j.curve >= 0);
  }
  /** What a camera sees from now on, in the smallest of its pictures: it stands in a panel. */
  async looks(id) {
    const modes = this.hello.cameras?.[id]?.modes, size = (m) => m.size[0] * m.size[1];
    if (!modes?.length) return;
    const mode = modes.reduce((best, m, i) => (size(m) < size(modes[best]) ? i : best), 0), said = await this.ask({ do: "sees", of: [id], mode, one_in: Math.max(1, Math.round(modes[mode].rate / SIGHTS)) });
    if (said.error) return this.fails(said);
    // Somebody may have looked away in the meantime.
    if (this.looking.has(id)) this.sights.set(said.rows, id);
    else this.ask({ do: "stop", rows: said.rows });
  }
  look(id, on) {
    if (!on) {
      this.looking.delete(id);
      for (const [number, of] of this.sights) if (of === id) this.sights.delete(number), this.ask({ do: "stop", rows: number });
    } else if (!this.looking.has(id)) this.looking.add(id), (this.asking = (this.asking ?? Promise.resolve()).catch(() => {}).then(() => this.looking.has(id) && ![...this.sights.values()].includes(id) && this.looks(id)));
  }
  async asked(request) {
    const said = await this.ask(request);
    if (said.error) throw new Error(said.error[0]?.message);
    return said;
  }

  // ----------------------------------------------------------------- what comes

  numbers(view) {
    // The one before still comes in until the next has begun.
    if (this.over) return;
    const kind = view.getUint8(0), number = view.getUint16(2, true), at = view.getFloat64(8, true);
    if (kind === 1 && number === this.rows?.number) return this.row(at, view);
    if (kind === 3 && this.sights.has(number)) return this.hear({ is: "sight", id: this.sights.get(number), at, wide: view.getUint16(16, true), high: view.getUint16(18, true), pixels: new Uint8Array(view.buffer, PICTURE_HEAD) });
    if (kind !== 2 || number !== this.shows?.number) return;
    const id = this.shows.ids[view.getUint32(4, true)], wide = view.getUint16(16, true), high = view.getUint16(18, true);
    this.hear({ is: "show", id, wide, high, colours: view.getUint8(1), pixels: new Uint8Array(view.buffer, PICTURE_HEAD) });
  }
  row(at, view) {
    const { goes, count } = this.rows, values = new Float32Array(count).fill(NaN);
    const free = new Map();
    let o = HEAD;
    for (const to of goes) {
      if (to.free !== undefined) {
        const all = Array.from({ length: 7 }, (_, i) => view.getFloat32(o + 4 * i, true));
        free.set(to.free, { at: all.slice(0, 3), turn: all.slice(3) }), (o += 28);
        continue;
      }
      const v = view.getFloat32(o, true);
      o += 4;
      if (to.curve !== undefined) values[to.curve] = v;
      else if (to.lamp) this.hear({ is: "show", id: to.lamp, amps: Number.isNaN(v) ? 0 : v });
      else this.hear({ is: "show", id: to.sound, hertz: Number.isNaN(v) ? 0 : v, duty: 0.5 });
    }
    const poses = this.joints.length || free.size ? posed(this.scene().links, new Map(this.joints.map((j) => [j.link, values[j.curve] || 0])), free) : null;
    (this.last = poses), (this.values = values), (this.until = at);
    if (this.held) this.pull();
    this.hear({ is: "row", at, values, poses });
  }
  /** What stands where: buttons, plugs, whatever the world does to it. */
  stands(world) {
    for (const [id, value] of Object.entries(world?.set ?? {})) {
      this.hear({ is: "set", id, value });
      if (this.stops.includes(id)) this.hear({ is: "marks", beyond: [], first: null, stopped: value > 0 });
    }
  }

  /** Another beginning: `seconds` is an earlier time. */
  back({ seconds, world, plays }) {
    (this.over = false), (this.goals = null), (this.until = seconds);
    this.words.clear();
    this.hear({ is: "back", at: seconds, scenario: plays?.scenario ?? null });
    this.stands(world);
    // What somebody has moved since he asked for it
    for (const [id, value] of this.mine) this.hear({ is: "set", id, value });
    this.mine.clear();
  }
  paced(rate) { if (rate !== null && rate !== undefined) this.hear({ is: "rate", rate }); }

  told(said) {
    switch (said.told) {
      case "heard": return this.heard(said);
      case "did": return said.who !== this.hello.you && this.stands(said);
      case "pace": return this.hear({ is: "pace", pace: said.pace / (this.rate || 1) });
      case "rate": return (this.rate = said.rate), this.paced(said.rate);
      case "played": return this.hear({ is: "done", scenario: said.scenario });
      case "back": return this.back(said);
      case "same": return this.knows({ ...this.hello, ...said.hello, you: this.hello.you });
      case "new": {
        this.knows({ ...said.hello, you: this.hello.you, can: said.hello.can ?? this.hello.can });
        this.asks().catch((e) => this.hear({ is: "broken", why: e.message }));
        this.back({ ...said, world: said.world ?? said.hello.world, plays: said.plays ?? said.hello.plays });
        return this.heard(said);
      }
    }
  }
  heard({ heard, log }) {
    for (const [id, said] of Object.entries(heard ?? {})) {
      const words = this.words.get(id) ?? { read: new TextDecoder(), open: "" }, lines = (words.open + words.read.decode(bytes(said), { stream: true })).split("\n");
      words.open = lines.pop();
      this.words.set(id, words);
      for (const line of lines) this.hear({ is: "line", id, line: line.replace(/\r$/, "") });
    }
    for (const l of log ?? []) if (l.fault) this.hear({ is: "fault", at: l.at, who: l.part, text: l.text });
  }

  // ----------------------------------------------------------------- what is done

  /** A spring from the place that somebody holds to where he pulls it, as in the simulation of the page. */
  pull() {
    const { link, point, to, most, reach } = this.held, row = this.last;
    if (!row || !to) return;
    const [px, py, pz, w, x, y, z] = row.subarray(7 * link, 7 * link + 7), [a, b, c] = point;
    const at = [
      px + (1 - 2 * (y * y + z * z)) * a + 2 * (x * y - w * z) * b + 2 * (x * z + w * y) * c,
      py + 2 * (x * y + w * z) * a + (1 - 2 * (x * x + z * z)) * b + 2 * (y * z - w * x) * c,
      pz + 2 * (x * z - w * y) * a + 2 * (y * z + w * x) * b + (1 - 2 * (x * x + y * y)) * c,
    ];
    const way = to.map((t, i) => t - at[i]), long = Math.hypot(...way), force = long > 0 ? (Math.min(long / reach, 1) * most) / long : 0;
    this.ask({ do: "touch", push: { [this.scene().links[link].name]: { newtons: way.map((v) => v * force), at_mm: point.map((v) => v * 1000) } } });
  }
  hold(held) {
    if (this.held && this.held.link !== held?.link) this.ask({ do: "touch", push: { [this.scene().links[this.held.link].name]: { newtons: [0, 0, 0], at_mm: [0, 0, 0] } } });
    this.held = held;
  }
  /** The order names every joint: those that nobody leads go where they were sent last, or stay. A finger on a slider gives the newest one ten times
   *  a second. */
  goes(goals) {
    const joints = this.hello.things.filter((x) => x.kind === "joint" && x.driven), at = (j) => this.joints.find((x) => x.id === j.id);
    this.goals = { ...Object.fromEntries(joints.map((j) => [j.id, this.values?.[at(j)?.curve] ?? j.value ?? 0])), ...this.goals, ...goals };
    this.later ??= setTimeout(() => { this.later = null; if (this.wire) this.commands({ do: "go", to: this.goals }); }, 100);
  }
  /** Whoever clicks commands from then on: a program that did has to ask for it again. */
  commands(request) { return this.ask({ do: "take" }), this.ask(request).then((said) => (this.fails(said), said)); }
  do(m) {
    if (!this.hello) return;
    switch (m.do) {
      case "begin": return (this.over = true), this.mine.clear(), this.commands({ do: "play", scenario: m.scenario }).then((said) => said.error && (this.over = false));
      case "set": return this.mine.set(m.id, m.value), this.ask({ do: "step", seconds: 0, set: { [m.id]: m.value } }).then((said) => this.fails(said));
      case "say": return this.commands({ do: "step", seconds: 0, send: { [m.id]: hex(m.text) } });
      case "stop": return this.ask({ do: "step", seconds: 0, set: Object.fromEntries(this.stops.map((id) => [id, m.pressed ? 1 : 0])) }).then((said) => this.fails(said)), this.stands({ set: Object.fromEntries(this.stops.map((id) => [id, m.pressed ? 1 : 0])) });
      case "joint": return this.goes(m.goals);
      case "hold": return this.hold(m.held);
      case "rate": return this.commands({ do: "rate", rate: m.rate });
      case "look": return this.look(m.id, m.on);
    }
  }
}
