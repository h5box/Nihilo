// The sections of the page, in the order in which one decides. Each is made from
// the data alone, so that another language only means to make them again.

/** What the reader has chosen. It outlives a change of the language. */
const state = { run: 0, device: 0, time: null, nets: null, view: null, part: null, side: "above", open: new Set() };

// ---------------------------------------------------------------------------
// Building blocks

function section(id, title, intro, ...content) {
  return el("section", { id, "aria-labelledby": `${id}-title` },
    el("h2", { id: `${id}-title` }, say(title)), intro && el("p", { class: "intro" }, intro), content);
}

/** Makes one section again, in the place where it is. */
const renew = (id, make) => put(document.getElementById(id), [...safely(id, make).childNodes]);

const card = (...content) => el("div", { class: "card" }, content);
const empty = (key) => el("p", { class: "empty" }, say(key));

const ICONS = {
  good: "M5 10.5l3.4 3.4L15 7",
  bad: "M6 6l8 8M14 6l-8 8",
  warning: "M10 5.5v5.5M10 14.2v.3",
  open: "",
  note: "M10 9v5.5M10 5.6v.3",
};

function icon(name) {
  const shape = name === "warning"
    ? svg("path", { class: "disc", d: "M10 1.6 19 17.6H1z", "stroke-linejoin": "round" })
    : svg("circle", { class: "disc", cx: 10, cy: 10, r: 9 });
  return svg("svg", { class: `icon ${name}`, viewBox: "0 0 20 20", "aria-hidden": "true" }, shape, svg("path", { class: "sign", d: ICONS[name] }));
}

/** Something that can be unfolded and stays so when the language changes. */
function fold(id, summary, ...content) {
  return el("details", {
    open: state.open.has(id),
    on: { toggle: (e) => state.open[e.currentTarget.open ? "add" : "delete"](id) },
  }, el("summary", null, summary), content);
}

/** A table that becomes a list of cards where the page is narrow. */
function table(heads, rows, props) {
  const named = heads.map((h) => [h].flat());
  return el("table", { class: "stack", ...props },
    el("thead", null, el("tr", null, named.map(([key, kind]) => el("th", { scope: "col", class: kind }, key && say(key))))),
    el("tbody", null, rows.map((row) => el("tr", { class: row.kind },
      (row.cells ?? row).map((cell, i) => el("td", { class: named[i][1], "data-label": named[i][0] && words(named[i][0]) }, el("div", null, cell)))))));
}

/** Lines of a table that everybody sees, and how many may follow them before
 *  they are folded away. */
const FEW = 6;
const OVER = 2;

/** A table whose first lines tell the most. */
function longTable(id, heads, rows) {
  if (rows.length <= FEW + OVER) return table(heads, rows);
  return [table(heads, rows.slice(0, FEW)), fold(id, say("more", { n: live(plain(rows.length - FEW)) }), table(heads, rows.slice(FEW)))];
}

/** Between parts of a sentence, and before what explains the first of them. */
const comma = () => (lang === "zh" ? "\uff0c" : ", ");
const colon = () => (lang === "zh" ? "\uff1a" : ": ");
/** Before what goes further. */
const semicolon = () => (lang === "zh" ? "\uff0c" : "; ");
/** Between things of the same kind. */
const enumeration = () => (lang === "zh" ? "\u3001" : ", ");
/** Between sentences; Chinese marks bring their own room. */
const space = () => (lang === "zh" ? "" : " ");

const brackets = (...content) => (lang === "zh" ? ["\uff08", content, "\uff09"] : ["(", content, ")"]);

/** How many things a list of the data has. */
const count = (path) => el("span", { class: "n", "data-count": path }, plain(at(path).length));

const partName = (id) => raw(`parts.${id}.path`, { class: "name" });
const netName = (id) => raw(`nets.${id}.name`, { class: "name" });

const oneLine = (text) => visible(text ?? "").replace(/\n/g, "\u240a").replace(/\t/g, "\u2409");
const quoted = (code) => ["\u201c", code, "\u201d"];

/** Text of the device in quotes, on one line. */
const quote = (path) => quoted(el("code", { "data-text": path }, oneLine(at(path))));

/** The same with a range in the place of every `{}`, which stands for a number. */
function quoteRanges(path, ranges) {
  const range = (i) => {
    const { min, max } = at(ranges)[i] ?? {};
    const [low, high] = ["min", "max"].map((end) => num(`${ranges}.${i}.${end}`, "count"));
    return el("span", { class: "range" }, min == null ? (max == null ? "\u2026" : ["\u2264\u00a0", high]) : max == null ? ["\u2265\u00a0", low] : [low, "\u00a0\u2026\u00a0", high]);
  };
  return quoted(el("code", { "data-pattern": path }, oneLine(at(path)).split("{}").map((text, i) => [i > 0 && range(i - 1), text])));
}

/** What a meter calls open. */
const OPEN_OHMS = 1e9;

/** "between 3.2 V and 3.4 V", "exactly 0" */
function within(path, how) {
  const { min, max: most } = at(path);
  const max = how === "ohms" && most >= OPEN_OHMS ? null : most;
  const key = min == null ? (max == null ? "any" : "at_most") : max == null ? "at_least" : min === max ? "exactly" : "between";
  return say(key, { min: num(`${path}.min`, how), max: num(`${path}.max`, how) });
}

/** What a stage found. */
function findings(path, which = [...at(path).keys()]) {
  return el("ul", { class: "findings" }, which.map((i) => [at(path)[i], i]).map(([f, i]) =>
    el("li", null, icon({ error: "bad", warning: "warning", note: "note" }[f.severity]),
      el("div", null,
        el("p", null, el("span", { class: "sr" }, say(`severity_${f.severity}`), colon()), raw(`${path}.${i}.message`)),
        f.help && el("p", { class: "muted" }, say("advice"), space(), raw(`${path}.${i}.help`)),
        el("p", { class: "muted small" }, raw(`${path}.${i}.code`), f.place && ["  ", raw(`${path}.${i}.place`)])))));
}

// ---------------------------------------------------------------------------
// Verdict and key figures

function overview() {
  const { verdict, found, device, facts, runs, unplayed } = DATA;
  const [kind, key] = verdict.ready ? ["good", "ready"] : verdict.board_ready ? ["warning", "board_ready"] : device.package ? ["bad", "not_ready"] : ["warning", "draft"];
  const list = (severity, text) => {
    const which = [...found.keys()].filter((i) => found[i].severity === severity);
    return which.length > 0 && fold(`found-${severity}`, many(text, which.length, { n: num(`verdict.${text}`, "count") }), findings("found", which));
  };
  if (verdict.errors) state.open.add("found-error");
  /** "Not worked out yet: the enclosure, the test at the factory." */
  const listed = (list, key, prefix) => list.length > 0 &&
    el("p", null, say(key), colon(), list.map((m, i) => [i ? enumeration() : "", say(`${prefix}_${m}`)]), lang === "zh" ? "。" : ".");
  return el("section", { id: "overview", "aria-label": words("nav_overview") },
    el("h1", null, raw("device.name"), " ", el("small", null, raw("device.version"))),
    el("p", { class: "brief" }, raw("device.brief")),
    el("div", { class: `verdict ${kind}` }, icon(kind),
      el("div", null,
        el("h2", null, say(key)),
        el("p", null, say(`${key}_why`)),
        listed(verdict.broken, "unkept", "unkept"), listed(verdict.missing, "missing", "stage"),
        list("error", "errors"), list("warning", "warnings"))),
    el("div", { class: "tiles" },
      tile("cost", "cost", "cost_each", facts.cost && {
        value: num("facts.cost.each_usd", "usd"), bar: [facts.cost.each_usd, facts.cost.limit_usd], wide: true,
        notes: [
          note(limit("facts.cost.limit_usd", "usd"), broken("cost")),
          note(many("cost_lot", facts.cost.quantity, { lot: num("facts.cost.lot_usd", "usd"), n: num("facts.cost.quantity", "count") })),
          unpriced("facts.cost.unpriced"),
        ],
      }),
      tile("device", "size", facts.size.enclosed ? "size" : "size_board", {
        value: box("facts.size.mm"),
        notes: [note(facts.size.limit_mm ? say("limit", { limit: box("facts.size.limit_mm") }) : say("no_limit"), broken("size")),
          facts.size.plugged_mm && note(say("with_plugs", { size: box("facts.size.plugged_mm"), names: raw("facts.size.plugged") })),
          facts.size.plugs && note(say("no_plugs", { names: raw("facts.size.plugs") }))],
      }),
      tile("does", "supply", "supply", facts.supply && {
        value: num("facts.supply.avg_amps", "amps"), bar: [facts.supply.avg_amps, facts.supply.limit_amps],
        notes: [note(limit("facts.supply.limit_amps", "amps"), broken("supply")), note(say("supply_note", { peak: num("facts.supply.peak_amps", "amps") }))],
      }),
      tile("physics", "heat", "hottest", facts.hottest && {
        value: num("facts.hottest.chip_c", "celsius"), bar: [facts.hottest.chip_c, facts.hottest.limit_c, facts.hottest.ambient_c],
        notes: [
          note(facts.hottest.limit_c == null ? say("no_chip_limit") : limit("facts.hottest.limit_c", "celsius"), tooWarm(facts.hottest)),
          note(say("hottest_note", { part: partName(facts.hottest.part), ambient: num("facts.hottest.ambient_c", "celsius") })),
          facts.tightest && tightest(facts.tightest),
        ],
      }),
      tile("does", "promises", "promises", facts.promises && {
        value: share("facts.promises"), all: true, short: unplayed.length > 0,
        notes: [note([many("promises_note", runs.length, { n: count("runs") }),
          unplayed.length > 0 && [semicolon(), many("promises_unplayed", unplayed.length, { n: count("unplayed") })]])],
      }),
      tile("attacks", "attacks", "attacks", facts.attacks && {
        value: share("facts.attacks"), all: true, short: facts.attacks.unjudged > 0,
        notes: [facts.attacks.unjudged > 0 && note(many("attacks_unjudged", facts.attacks.unjudged, { n: num("facts.attacks.unjudged", "count") })), note(attacksTold())],
      }),
      tile("test", "mistakes", "mistakes", facts.test && {
        value: num("facts.test.percent", "percent"),
        notes: [note(say("mistakes_note", { good: num("facts.test.good", "count"), all: num("facts.test.all", "count") }))],
      })));
}

const limit = (path, how) => (at(path) == null ? say("no_limit") : say("limit", { limit: num(path, how) }));
const share = (path) => say("share", { good: num(`${path}.good`, "count"), all: num(`${path}.all`, "count") });
const box = (path) => [0, 1, 2].map((i) => [i ? " \u00d7 " : "", num(`${path}.${i}`, "length")]).concat("\u00a0mm");

/** The part for which it is warmest, if that is not the hottest one. */
function tightest(h) {
  const over = tooWarm(h);
  return el("span", { class: `note ${over ? "bad" : "muted"}` }, over && [icon("bad"), " "], say(over ? "tightest_over" : "tightest_note", {
    part: partName(h.part), chip: num("facts.tightest.chip_c", "celsius"), limit: num("facts.tightest.limit_c", "celsius"),
  }));
}

/** Whether a limit or promise does not hold. */
const broken = (what) => DATA.verdict.broken.includes(what);
const tooWarm = (h) => h.limit_c != null && h.chip_c > h.limit_c;
/** What a value is held against, with a mark if it does not hold. */
const bound = (text, over, kind = "") => el("span", { class: `${kind} ${over ? "bad" : "muted"}` }, over && [icon("bad"), " "], text, over && [comma(), say("over")]);
const note = (text, over) => bound(text, over, "note");

/** What a sum of money lacks. */
const unpriced = (path) => at(path) > 0 && el("span", { class: "note" }, icon("warning"), " ", many("unpriced", at(path), { n: num(path, "count") }));

/** A key figure, which leads to the section that explains it. */
function tile(target, name, title, fact) {
  return el("a", { class: `tile${fact?.wide ? " wide" : ""}${name === "size" ? " long" : ""}`, href: `#${target}` },
    el("span", { class: "label" }, say(title)),
    el("span", { class: "value" }, fact ? fact.value : "\u2013", fact?.all && icon(broken(name) ? "bad" : fact.short ? "warning" : "good")),
    fact?.bar && meter(...fact.bar),
    fact ? fact.notes : note(say("unknown")));
}

// ---------------------------------------------------------------------------
// The device

let stage = null;

function deviceSection() {
  const { model } = DATA;
  if (!model) return section("device", "device_title", null, empty("device_none"));
  const info = el("div", { class: "info card", id: "info", "aria-live": "polite" });
  const view = el("div", { class: "stage" });
  const parts = DATA.parts.map((p, i) => ({ ...p, i })).filter((p) => p.outline);
  parts.sort((a, b) => a.refdes.localeCompare(b.refdes, "en", { numeric: true }));
  const list = el("select", { "aria-label": words("find"), on: { change: (e) => choosePart(e.target.value === "" ? null : Number(e.target.value), true) } },
    el("option", { value: "" }, say("find_none")),
    parts.map((p) => el("option", { value: p.i, "data-text": `parts.${p.i}.path` }, visible(p.path))));
  const node = section("device", "device_title", say("device_intro"),
    el("div", { class: "bar" }, stateSwitch(view), heatSwitch(), el("label", { class: "find" }, el("span", null, say("find")), list)),
    el("div", { class: "show" }, view, info));
  putStage(view);
  put(info, partCard(state.part));
  list.value = state.part ?? "";
  return node;
}

/** Makes the 3D picture. That takes longer than all the rest, which is there
 *  before it. */
function wakeStage() {
  if (!DATA.model) return;
  try {
    stage = new Stage(el("canvas", { tabindex: 0, role: "application" }), DATA.model, {
      picked: (part) => choosePart(part),
      hovered(part, x, y) {
        stage.canvas.style.setProperty("cursor", part == null ? "" : "pointer");
        if (part == null) return tip.hide();
        const { left, top } = stage.canvas.getBoundingClientRect();
        tip.show(left + x, top + y, el("strong", null, partName(part)), el("div", null, say(`class_${DATA.parts[part].class}`)));
      },
    });
  } catch (e) {
    // Without the graphics card there is still the picture of the board.
    stage = false;
  }
  renew("device", deviceSection);
  moveTo(state.time);
}

/** The canvas is made once and moves along when the page is made again. */
function putStage(view) {
  if (stage === null) return;
  if (stage === false) return put(view, flatBoard());
  stage.canvas.setAttribute("aria-label", words("canvas"));
  const button = (key, sign, act) => el("button", { type: "button", title: words(key), "aria-label": words(key), on: { click: act } }, svg("svg", { viewBox: "0 0 20 20", "aria-hidden": "true" }, svg("path", { d: sign })));
  put(view, stage.canvas,
    el("div", { class: "tools" },
      button("zoom_in", "M10 4v12M4 10h12", () => stage.zoom(0.8)),
      button("zoom_out", "M4 10h12", () => stage.zoom(1.25)),
      button("turn_over", "M4 8a6.5 6.5 0 0 1 11.5-2M16 12A6.5 6.5 0 0 1 4.500 14M15.800 2.500V6.300H12M4.200 17.500V13.700H8", () => stage.turnOver()),
      button("reset", "M4 9.500 10 4l6 5.500M6 8.500V16h8V8.500", () => stage.reset())),
    el("div", { class: "legend", hidden: !stage.heat }, heatLegend()));
}

function stateSwitch(view) {
  const has = (kind) => DATA.model.items.some((i) => i.kind === kind);
  if (stage === false || !(has("lid") || has("solid"))) return null;
  const mode = stage?.mode ?? "closed";
  return choice("state", [["closed", "closed"], ...(has("lid") ? [["opened", "opened"]] : []), ["board", "board_only"]], mode, (m) => stage?.show(m));
}

/** A row of buttons of which one is down. */
function choice(label, options, now, act) {
  const buttons = options.map(([value, key]) => el("button", {
    type: "button", role: "radio", "aria-checked": String(value === now),
    on: {
      click: () => {
        for (const b of buttons) b.setAttribute("aria-checked", String(b === buttons[options.findIndex((o) => o[0] === value)]));
        act(value);
      },
    },
  }, typeof key === "string" ? say(key) : key));
  return el("div", { class: "choice", role: "radiogroup", "aria-label": words(label) }, buttons);
}

function heatSwitch() {
  if (!DATA.heat || stage === false) return null;
  const input = el("input", { type: "checkbox", role: "switch", checked: Boolean(stage?.heat), on: { change: (e) => showHeat(e.target.checked) } });
  return el("label", { class: "switch" }, input, el("i"), say("temperature"));
}

/** Lays the temperature over the board, which has to be in sight for that. */
function showHeat(on) {
  if (!stage) return;
  stage.warm(on);
  document.querySelector(".switch input").checked = on;
  document.querySelector(".legend").hidden = !on;
  if (on && stage.mode === "closed") document.querySelectorAll("#device .choice button")[2]?.click();
}

function heatLegend() {
  if (!DATA.heat) return null;
  const [low, high] = warmRange();
  return [
    el("div", null, say("scale_from_to")),
    el("div", { class: "ramp" }),
    el("div", { class: "ends" }, tick(low, "celsius"), tick((low + high) / 2, "celsius"), tick(high, "celsius")),
  ];
}

/** Shows a part in the picture and what is known about it. */
function choosePart(part, fromList) {
  state.part = part;
  if (stage) {
    // What was chosen by its name may be hidden.
    if (fromList && part !== null && stage.mode === "closed") document.querySelectorAll("#device .choice button")[1]?.click();
    stage.choose(part);
  }
  put(document.getElementById("info"), partCard(part));
  document.querySelector(".find select").value = part ?? "";
  for (const p of document.querySelectorAll(".flat polygon")) p.classList.toggle("chosen", Number(p.dataset.part) === part);
}

function partCard(id) {
  if (id === null) return [el("p", { class: "muted" }, say("hint_card")), stage !== false && el("p", { class: "muted small" }, say(matchMedia("(pointer: coarse)").matches ? "hint_touch" : "hint"))];
  const p = DATA.parts[id];
  const path = `parts.${id}`;
  const row = (key, ...value) => el("div", null, el("dt", null, say(key)), el("dd", null, value));
  const bare = p.class === "test_point";
  return [
    el("button", { type: "button", class: "close", "aria-label": words("close"), on: { click: () => choosePart(null) } }, icon("bad")),
    el("h3", null, raw(`${path}.path`), " ", el("small", null, raw(`${path}.refdes`))),
    el("p", null, el("strong", null, say(`class_${p.class}`)), p.value && [" ", raw(`${path}.value`)], `class_${p.class}_does` in TEXTS[lang] && TEXTS[lang][`class_${p.class}_does`] && [colon(), say(`class_${p.class}_does`)]),
    p.about && el("p", { class: "muted" }, raw(`${path}.about`)),
    el("dl", null,
      !bare && row("price", p.usd == null ? say("price_unknown") : num(`${path}.usd`, "usd")),
      p.heat && row("chip_heat", num(`${path}.heat.chip_c`, "celsius"), p.heat.limit_c != null && [" ", bound(brackets(limit(`${path}.heat.limit_c`, "celsius")), tooWarm(p.heat), "small")]),
      p.heat && row("board_heat", num(`${path}.heat.board_c`, "celsius")),
      p.heat?.watts > 0 && row("watts", num(`${path}.heat.watts`, "watts")),
      !bare && p.mpn && row("number", raw(`${path}.maker`), " ", raw(`${path}.mpn`, { class: "whole" })),
      row("side", say(p.below ? "side_below" : "side_above"))),
    p.heat && el("p", { class: "muted small" }, say("heat_room", { ambient: num("heat.ambient_c", "celsius") })),
    p.own && el("p", { class: "own" }, el("strong", null, say("own")), colon(), say(p.owned ? "owned_note" : "own_note")),
    bare && el("p", { class: "muted small" }, say("bare_copper")),
  ];
}

/** The board as a picture, with an outline around each part. */
function flatBoard() {
  const { board } = DATA.model;
  const picture = el("div", { class: "flat" });
  const paint = () => {
    const above = state.side === "above";
    const [w, h] = [board.width + 2 * board.margin, board.height + 2 * board.margin];
    // The lower side is shown as if the board were turned over.
    const x = (v) => (above ? v : board.width - v) + board.margin;
    // Large parts first, so that one can point at the small ones beside and below.
    const size = ({ outline: [a, b, c] }) => Math.hypot(b[0] - a[0], b[1] - a[1]) * Math.hypot(c[0] - b[0], c[1] - b[1]);
    const here = DATA.parts.map((p, i) => [p, i]).filter(([p]) => p.outline && p.below !== above).sort(([a], [b]) => size(b) - size(a));
    const outlines = here.map(([p, i]) => svg("polygon", {
      points: p.outline.map(([px, py]) => `${x(px)},${board.height - py + board.margin}`).join(" "),
      "data-part": i, class: i === state.part ? "chosen" : null, on: { click: () => choosePart(i) },
    }, svg("title", { "data-text": `parts.${i}.path` }, visible(p.path))));
    const image = el("img", { src: PICTURES[above ? "board-top" : "board-bottom"].src, alt: words(above ? "from_above" : "from_below") });
    put(picture, image, svg("svg", { viewBox: `0 0 ${w} ${h}` }, outlines));
  };
  paint();
  return el("div", null, el("p", { class: "muted" }, say("no_3d")),
    choice("side", [["above", "from_above"], ["below", "from_below"]], state.side, (side) => ((state.side = side), paint())), picture);
}

// ---------------------------------------------------------------------------
// What it does

/** What changes when time moves. */
let onTime = [];

const run = () => DATA.runs[state.run];
const runPath = () => `runs.${state.run}`;
const deviceRun = () => run().devices[state.device];
const devicePath = () => `${runPath()}.devices.${state.device}`;

function doesSection() {
  if (!DATA.runs.length) return section("does", "does_title", null, empty("does_none"));
  const tabs = el("div", { class: "tabs", role: "tablist", "aria-label": words("situation") }, DATA.runs.map((r, i) =>
    el("button", { type: "button", role: "tab", "aria-selected": String(i === state.run), "aria-controls": "run", on: { click: () => chooseRun(i) } },
      icon(r.passed ? "good" : "bad"), raw(`runs.${i}.name`), el("span", { class: "sr" }, " (", say(r.passed ? "all_kept" : "not_all_kept"), ")"))));
  const body = el("div", { id: "run", role: "tabpanel" });
  const thinks = DATA.runs.some((r) => r.devices.some((d) => d.firmware.length));
  const left = DATA.unplayed.length > 0 && el("p", { class: "unplayed note" }, icon("warning"), " ", say("unplayed"), colon(),
    DATA.unplayed.map((_, i) => [i ? enumeration() : "", raw(`unplayed.${i}`, { class: "name" })]));
  const node = section("does", "does_title", say(thinks ? "does_intro" : "does_intro_plain"), tabs, left, body);
  put(body, runView());
  return node;
}

function chooseRun(i, device = 0) {
  pause();
  Object.assign(state, { run: i, device, time: null, view: null });
  document.querySelectorAll("#does .tabs button").forEach((b, k) => b.setAttribute("aria-selected", String(k === i)));
  put(document.getElementById("run"), runView());
  renew("signals", signalsSection);
  moveTo(firstLook());
}

/** Where a run is shown first: at its end or, when everything is dark by then, where one
 *  picture or light was to be seen the longest. */
function firstLook() {
  if (!DATA.runs.length) return 0;
  const { films, lights } = deviceRun();
  const spans = (at, lit) => at.map((from, i) => ({ from, to: at[i + 1] ?? Infinity, lit: lit(i) })).filter((x) => x.lit);
  const seen = [
    ...films.flatMap((film) => spans(film.at, (i) => pictures(film)[i].some((v) => v !== 0))),
    ...lights.flatMap((l) => spans(l.at, (i) => l.colours[i] !== "#000000"))];
  if (!seen.length || seen.some((x) => x.to === Infinity)) return run().seconds;
  return seen.reduce((a, b) => (b.to - b.from > a.to - a.from ? b : a)).from;
}

function runView() {
  const r = run();
  onTime = [];
  const n = r.devices.length;
  const wide = r.devices.map((_, i) => [i, say("device_number", { n: live(plain(i + 1)), all: live(plain(n)) })]);
  return [
    r.fidelity === "fast" && el("p", { class: "muted small" }, say("coarse")),
    n > 1 && el("div", { class: "bar" }, choice("which_device", wide, state.device, (i) => chooseRun(state.run, i))),
    timeline(),
    el("div", { class: "two" }, displayCard(), consoleCard()),
    el("div", { class: "two" }, promisesCard(), energyCard()),
  ];
}

/** When a promise is decided. */
const decided = (p) => p.at ?? run().seconds;

function timeline() {
  const r = run();
  const path = runPath();
  const slider = el("input", {
    type: "range", min: 0, max: r.seconds, step: r.seconds / 1000, "aria-label": words("time"),
    on: { input: (e) => (pause(), moveTo(Number(e.target.value))) },
  });
  slider.value = state.time ?? firstLook();
  const clock = el("span", { class: "clock" });
  const button = el("button", { type: "button", class: "play", on: { click: () => (playing ? pause() : play()) } });
  const events = r.events.map((e, i) => ({ ...e, i })).sort((a, b) => a.at - b.at);
  const items = events.map((e) => el("li", null, el("button", { type: "button", on: { click: () => (pause(), moveTo(e.at)) } },
    num(`${path}.events.${e.i}.at`, "moment"), el("span", null, eventText(e, `${path}.events.${e.i}`)))));
  onTime.push((t) => {
    slider.value = t;
    slider.style.setProperty("--share", `${(100 * t) / r.seconds}%`);
    slider.setAttribute("aria-valuetext", SHOW.moment(t));
    put(clock, say("now", { t: live(SHOW.moment(t)), end: num(`${path}.seconds`, "moment") }));
    items.forEach((li, i) => li.classList.toggle("past", events[i].at <= t));
  });
  showPlaying = () => {
    put(button, svg("svg", { viewBox: "0 0 20 20", "aria-hidden": "true" }, svg("path", { d: playing ? "M6 4h3v12H6zM11 4h3v12h-3z" : "M6 3.500 16 10 6 16.500z" })), el("span", { class: "sr" }, say(playing ? "pause" : "play")));
  };
  showPlaying();
  return card(
    el("div", { class: "time" }, button,
      el("div", { class: "track" }, slider, events.map((e) => el("i", { class: "mark", style: { left: `${(100 * e.at) / r.seconds}%` } }))), clock),
    el("div", { class: "events" },
      el("h3", null, say("happens")),
      el("p", { class: "muted" }, r.ambient_c != null && say("room_at", { ambient: num(`${path}.ambient_c`, "celsius") }), space(), !events.length && say("happens_nothing")),
      events.length > 0 && el("ol", null, items)));
}

function eventText(e, path) {
  const part = e.part == null ? null : partName(e.part);
  const time = e.over > 0 ? say("within_time", { t: num(`${path}.over`, "seconds") }) : e.hold > 0 ? say("for_time", { t: num(`${path}.hold`, "seconds") }) : [];
  const to = () => el("span", null, space(), e.device != null && run().devices.length > 1 && say("to_device", { n: live(plain(e.device + 1)) }));
  if (e.do === "ambient") return [say("event_room", { value: num(`${path}.celsius`, "celsius"), time }), to()];
  if (e.do === "send") return [say("event_send", { part, text: quote(`${path}.text`) }), to()];
  if (e.do === "hang") return [say("event_hang", { part }), to()];
  // A finger, a plug: things that are one way or the other.
  const turned = `event_${e.stimulus}_${e.value ? "on" : "off"}`;
  if (has(turned) && [0, 1].includes(e.value)) return [say(turned, { part, time }), to()];
  const known = has(`what_${e.stimulus}`);
  const what = say(known ? `what_${e.stimulus}` : "what_other", { part, name: raw(`${path}.stimulus`) });
  return [say("event_set", { what, value: num(`${path}.value`, "quantity", e.unit), time }), to(),
    !known && e.brief && el("small", null, raw(`${path}.brief`))];
}

/** The pictures of a display, each as its bytes. */
const pictures = once((film) => {
  const all = unpack(film.data);
  const size = all.length / film.at.length;
  // Each is stored as the difference to the one before.
  for (let i = size; i < all.length; i++) all[i] ^= all[i - size];
  return film.at.map((_, k) => all.subarray(k * size, (k + 1) * size));
});

const isDark = (film, t) => pictures(film)[Math.max(after(film.at, t) - 1, 0)].every((v) => v === 0);

/** Colour of displays that know only one. */
const PALE = [214, 238, 255];

/** What a display shows at a moment, drawn into a canvas of its own size. */
function showFilm(film, t, canvas) {
  const k = Math.max(after(film.at, t) - 1, 0);
  if (canvas.dataset.shot === String(k)) return false;
  canvas.dataset.shot = k;
  const pixels = pictures(film)[k];
  const c = canvas.getContext("2d");
  const image = c.createImageData(film.width, film.height);
  for (let i = 0; i < film.width * film.height; i++) {
    const v = film.bits === 1 ? ((pixels[i >> 3] >> (7 - (i & 7))) & 1) * 255 : pixels[i];
    for (let j = 0; j < 3; j++) image.data[4 * i + j] = film.bits === 24 ? pixels[3 * i + j] : (v * PALE[j]) / 255;
    image.data[4 * i + 3] = 255;
  }
  c.putImageData(image, 0, 0);
  return true;
}

const filmCanvas = (film) => el("canvas", { width: film.width, height: film.height, role: "img", "aria-label": words("display") });

function displayCard() {
  const { films, lights } = deviceRun();
  const path = devicePath();
  const shows = films.map((film) => filmCanvas(film));
  const lamps = lights.map((l) => el("i", { class: "lamp" }));
  onTime.push((t) => {
    films.forEach((film, i) => showFilm(film, t, shows[i]) && dark[i].classList.toggle("unseen", !isDark(film, t)));
    lights.forEach((l, i) => lamps[i].style.setProperty("--light", colourAt(l, t)));
  });
  const display = DATA.parts.some((p) => p.class === "display");
  const dark = films.map(() => el("figcaption", { class: "muted small" }, say("display_off")));
  return card(
    el("h3", null, say("display")),
    films.map((film, i) => el("figure", null, el("div", { class: "screen", style: { "--wide": film.width, "--high": film.height } }, shows[i]), dark[i],
      film.every > 1 && el("figcaption", { class: "muted small" }, say("every_shown", { n: num(`${path}.films.${i}.every`, "count") })))),
    !films.length && el("p", { class: "muted" }, say(display ? "display_dark" : "display_none")),
    lights.length > 0 && el("h3", null, say("lights")),
    lights.length > 0 && el("ul", { class: "lamps" }, lights.map((l, i) => el("li", null, lamps[i], partName(l.part), l.derived && el("span", { class: "muted small" }, " ", say("light_derived"))))));
}

const colourAt = (light, t) => light.colours[Math.max(after(light.at, t) - 1, 0)];

function consoleCard() {
  const { consoles, log } = deviceRun();
  const path = devicePath();
  const texts = consoles.map((c, i) => {
    const lines = c.text.split("\n");
    const box = el("pre", { tabindex: 0, "data-lines": `${path}.consoles.${i}.text` });
    onTime.push((t) => {
      const n = c.at ? after(c.at, t) : lines.length;
      if (box.dataset.shown === String(n)) return;
      box.dataset.shown = n;
      const text = visible(lines.slice(0, n).map((l) => l.replace(/\r$/, "")).join("\n"));
      put(box, text || el("span", { class: "muted" }, say("says_silent")));
      box.scrollTop = box.scrollHeight;
    });
    return [consoles.length > 1 && el("p", { class: "muted" }, raw(`${path}.consoles.${i}.part`)), box, !c.at && el("p", { class: "muted small" }, say("says_whole"))];
  });
  const faults = log.map((l, i) => ({ ...l, i })).filter((l) => l.fault);
  return card(el("h3", null, say("says")), el("p", { class: "muted small" }, say(consoles.length ? "says_note" : "says_none")), texts,
    faults.length > 0 && [el("h3", null, say("faults")), el("ul", { class: "findings" }, faults.map((l) => el("li", null, icon("bad"),
      el("p", null, num(`${path}.log.${l.i}.at`, "moment"), " ", raw(`${path}.log.${l.i}.part`, { class: "name" }), " ", raw(`${path}.log.${l.i}.text`)))))]);
}

function promisesCard() {
  const r = run();
  const path = runPath();
  const items = r.promises.map((p, i) => ({ ...p, i }));
  const rows = items.map((p) => {
    const mark = el("span", { class: "mark" });
    const result = el("span", { class: "muted small" });
    onTime.push((t) => {
      const open = t < decided(p);
      const now = open ? "open" : p.passed ? "good" : "bad";
      if (mark.dataset.now === now) return;
      mark.dataset.now = now;
      put(mark, icon(now), el("span", { class: "sr" }, say(open ? "open" : p.passed ? "kept" : "broken")));
      put(result, open ? say("open") : [say(p.passed ? "kept" : "broken"), p.measured && [comma(), say("measured", { value: measured(`${path}.promises.${p.i}.measured`) })]]);
    });
    return el("li", null, mark, el("div", null,
      el("p", null, promiseText(p, `${path}.promises.${p.i}`), r.devices.length > 1 && [space(), say("promise_on", { n: live(plain(p.device + 1)) })]), result));
  });
  return card(el("h3", null, say("promises_title")),
    rows.length ? el("ul", { class: "promises" }, rows) : el("p", { class: "muted" }, say("promises_none")),
    rows.length > 0 && fold("source", say("as_written"), el("ul", { class: "source" }, items.map((p) => el("li", null, raw(`${path}.promises.${p.i}.text`))))));
}

/** What the simulator saw. Its words are told in the language of the reader. */
function measured(path) {
  const text = at(path);
  const seen = `seen_${keyOf(text)}`;
  if (has(seen)) return say(seen);
  if (/^at \S+$/.test(text)) return say("seen_at", { at: piece(path, 1) });
  if (/^only at \S+$/.test(text)) return say("seen_only_at", { at: piece(path, 2) });
  if (/^\S+ pixels$/.test(text)) return say("seen_pixels", { n: piece(path, 0) });
  if (/^\S+ pixels at \S+$/.test(text)) return say("seen_pixels_at", { n: piece(path, 0), at: piece(path, 3) });
  const colors = () => [text.split(" ")[0].split("..").map(patch), piece(path, 0)];
  if (/^#\S+$/.test(text)) return colors();
  if (/^#\S+ at \S+$/.test(text)) return say("seen_color_at", { color: colors(), at: piece(path, 2) });
  return raw(path);
}

/** Beside the name of a colour: what it looks like. */
const patch = (color) => svg("svg", { class: "patch", viewBox: "0 0 10 10", "aria-hidden": "true" }, svg("circle", { cx: 5, cy: 5, r: 4.5, fill: color }));

function colorsWithin(path) {
  const { min, max } = at(path);
  const color = (end) => [patch(at(`${path}.${end}`)), raw(`${path}.${end}`)];
  return min === max ? color("min") : say("color_between", { min: color("min"), max: color("max") });
}

function promiseText(p, path) {
  const w = p.what;
  if (!w) return raw(`${path}.text`);
  const ofColor = w.kind.startsWith("color"), endsWithBy = w.by != null && ["lit", "color"].includes(w.kind);
  const between = (w.kind === "received" && w.from > 0) || (w.kind === "not_received" && (w.from > 0 || w.to < run().seconds));
  const parts = {
    part: w.part != null && partName(w.part), net: w.net != null && netName(w.net), text: w.text != null && quote(`${path}.what.text`),
    by: w.by != null && num(`${path}.what.by`, "seconds"), from: w.from != null && num(`${path}.what.from`, "seconds"), to: w.to != null && num(`${path}.what.to`, "seconds"),
    range: w.range && el("span", null, ofColor ? colorsWithin(`${path}.what.range`) : within(`${path}.what.range`, { volts: "volts", amps: "amps", frequency: "hertz" }[w.kind] ?? "count")),
  };
  return say(`promise_${w.kind}${endsWithBy ? "_by" : between ? "_between" : ""}`, parts);
}

function energyCard() {
  const { firmware, supply } = deviceRun();
  const [used, most] = [supply.avg_amps, DATA.facts.supply?.limit_amps];
  const path = devicePath();
  return card(el("h3", null, say("draws")),
    el("p", null, say("draws_note", { avg: num(`${path}.supply.avg_amps`, "amps"), peak: num(`${path}.supply.peak_amps`, "amps") })),
    meter(used, most),
    most != null && el("p", { class: "small" }, bound(limit("facts.supply.limit_amps", "amps"), used > most)),
    firmware.map((_, i) => {
      const f = `${path}.firmware.${i}`;
      return [el("h3", null, say("program"), firmware.length > 1 && [colon(), partName(firmware[i].chip)]), el("p", null, say("program_note", {
        busy: el("span", { class: "n", "data-from": `${f}.busy`, "data-scale": 100 }, SHOW.percent(100 * firmware[i].busy)),
        flash: num(`${f}.flash_bytes`, "bytes"), flash_total: num(`${f}.flash_total`, "bytes"),
        ram: num(`${f}.ram_bytes`, "bytes"), ram_total: num(`${f}.ram_total`, "bytes"),
      }))];
    }));
}

/** Shows everything as it was at a moment of the run. */
function moveTo(t) {
  if (!DATA.runs.length) return;
  state.time = t;
  for (const f of onTime) f(t);
  if (!stage) return;
  const { films, lights } = deviceRun();
  const key = [state.run, state.device, ...films.map((f) => after(f.at, t)), ...lights.map((l) => colourAt(l, t))].join();
  if (stage.shown === key) return;
  stage.shown = key;
  const shots = new Map(films.map((film) => {
    const canvas = filmCanvas(film);
    showFilm(film, t, canvas);
    return [film.part, canvas];
  }));
  stage.moment(shots, new Map(lights.map((l) => [l.part, colourAt(l, t)])));
}

let playing = 0;
let showPlaying = () => {};

function play() {
  const end = run().seconds;
  const from = state.time >= end ? 0 : state.time;
  const begin = performance.now();
  const step = () => {
    const t = Math.min(from + (performance.now() - begin) / 1000, end);
    moveTo(t);
    playing = t < end ? requestAnimationFrame(step) : 0;
    if (!playing) showPlaying();
  };
  playing = requestAnimationFrame(step);
  showPlaying();
}

function pause() {
  if (!playing) return;
  cancelAnimationFrame(playing);
  playing = 0;
  showPlaying();
}

// ---------------------------------------------------------------------------
// Signals

/** Wires that are shown until somebody chooses others. */
const TELLING = 6;

function signalsSection() {
  const recorded = DATA.runs.length ? deviceRun().waves : [];
  if (!recorded.length) return section("signals", "signals_title", null, empty("signals_none"));
  const r = run();
  const wires = DATA.signals.wires.filter((w) => recorded.some((x) => x.net === w.net));
  // The most telling of each kind first.
  const kinds = new Set();
  const first = wires.filter((w) => !kinds.has(w.role) && kinds.add(w.role)).concat(wires).map((w) => w.net);
  state.nets ??= new Set(first.slice(0, TELLING));
  const waves = new Waves();
  const wire = (w) => [netName(w.net), " ", el("span", { class: "muted" }, say(`role_${w.role}`))];
  const show = () => {
    const chosen = wires.filter((w) => state.nets.has(w.net));
    const marks = r.events.filter((e) => e.device == null || e.device === state.device).map((e) => e.at);
    waves.set(chosen.map((w) => ({ wave: recorded.find((x) => x.net === w.net), name: el("span", null, wire(w)) })), r.seconds, marks);
    none.hidden = chosen.length > 0;
  };
  const none = el("p", { class: "muted", hidden: true }, say("waves_none"));
  const chips = el("div", { class: "chips", role: "group", "aria-label": words("wires") }, wires.map((w) => el("button", {
    type: "button", "aria-pressed": String(state.nets.has(w.net)),
    on: {
      click: (e) => {
        const on = !state.nets.has(w.net);
        state.nets[on ? "add" : "delete"](w.net);
        e.currentTarget.setAttribute("aria-pressed", String(on));
        show();
      },
    },
  }, wire(w))));
  const { looks } = deviceRun();
  const look = el("select", { "aria-label": words("jump"), on: { change: (e) => {
    if (e.target.value === "") return;
    const l = looks[Number(e.target.value)];
    waves.look(l.from, l.to);
  } } }, el("option", { value: "" }, say("jump_none")), looks.map((l, i) => el("option", { value: i, "data-live": "" }, words(`look_${l.what}`, { name: visible(l.name), at: SHOW.moment(l.at) }))));
  waves.changed = () => (state.view = waves.view);
  waves.view = state.view ?? [0, r.seconds];
  const button = (key, sign, act) => el("button", { type: "button", "aria-label": words(key), title: words(key), on: { click: act } }, svg("svg", { viewBox: "0 0 20 20", "aria-hidden": "true" }, svg("path", { d: sign })));
  const node = section("signals", "signals_title", say("signals_intro"),
    card(chips,
      el("div", { class: "bar" },
        el("label", { class: "find" }, el("span", null, say("jump")), look),
        el("div", { class: "tools flat-tools" },
          button("zoom_in", "M10 4v12M4 10h12", () => waves.zoom(0.5)),
          button("zoom_out", "M4 10h12", () => waves.zoom(2)),
          el("button", { type: "button", class: "text", on: { click: () => waves.look(0, r.seconds) } }, say("whole_run")))),
      waves.node, none,
      el("p", { class: "muted small" }, say("waves_hint"), recorded.some((w) => w.hull) && [space(), say("waves_hull")])),
    eyesView(), edgesView());
  show();
  repaint.set("waves", () => waves.draw());
  return node;
}

function eyesView() {
  const { eyes, wires } = DATA.signals;
  if (!eyes.length) return null;
  return [
    el("h3", null, say("eye_title")), el("p", { class: "intro" }, say("eye_intro")),
    el("div", { class: "eyes" }, eyes.map((e, i) => {
      const path = `signals.eyes.${i}`;
      const role = wires.find((w) => w.net === e.net)?.role;
      return el("figure", { class: "card" }, el("figcaption", null, netName(e.net), " ", el("span", { class: "muted" }, role && say(`role_${role}`))), eyePicture(e, path),
        el("p", { class: "muted small" },
          say("eye_note", { n: num(`${path}.edges`, "count") }), comma(),
          say("eye_bit", { bit: num(`${path}.bit_seconds`, "seconds") })));
    }))];
}

function edgesView() {
  if (!DATA.edges.length) return null;
  const margin = (path) => [at(path) <= 0 && icon("bad"), num(path, "volts")];
  // Zero stands for an edge that no run has shown.
  const time = (path, most) => at(path) === 0 ? el("span", { class: "muted" }, say("not_seen")) : [most != null && at(path) > most && icon("bad"), num(path, "seconds")];
  return [
    el("h3", null, say("edges_title")), el("p", { class: "intro" }, say("edges_intro")),
    card(longTable("edges", [["signal"], ["rise", "r"], ["fall", "r"], ["allowed", "r"], ["reserve_high", "r"], ["reserve_low", "r"]], DATA.edges.map((e, i) => [
      netName(e.net), time(`edges.${i}.rise_seconds`, e.limit_seconds), time(`edges.${i}.fall_seconds`, e.limit_seconds),
      e.limit_seconds == null ? el("span", { class: "muted" }, say("none_stated")) : num(`edges.${i}.limit_seconds`, "seconds"),
      margin(`edges.${i}.high_margin_volts`), margin(`edges.${i}.low_margin_volts`),
    ])))];
}

// ---------------------------------------------------------------------------
// Heat, supplies, emissions

const estimate = () => el("span", { class: "badge" }, say("estimate"));

function physicsSection() {
  const { heat, rails, emissions } = DATA;
  if (!heat && !rails.length && !emissions.length) return section("physics", "physics_title", null, empty("physics_none"));
  return section("physics", "physics_title", null, heatView(), railsView(), emissionsView());
}

function heatView() {
  const { heat, parts } = DATA;
  if (!heat) return null;
  const row = (id) => {
    const h = parts[id].heat;
    const path = `parts.${id}.heat`;
    return [
      [partName(id), " ", el("span", { class: "muted" }, say(`class_${parts[id].class}`))], num(`${path}.watts`, "watts"), [tooWarm(h) && icon("bad"), num(`${path}.chip_c`, "celsius")],
      h.limit_c == null ? el("span", { class: "muted" }, say("none_stated")) : num(`${path}.limit_c`, "celsius"),
      meter(h.chip_c, h.limit_c, heat.ambient_c),
    ];
  };
  const heads = [["part"], ["makes", "r"], ["chip", "r"], ["limit_head", "r"], ["of_limit", "bar-cell"]];
  const over = heat.limit_c != null && heat.board_c > heat.limit_c;
  return [
    el("h3", null, say("heat_title"), " ", estimate()),
    el("p", { class: "intro" }, say(DATA.facts.size.enclosed ? "heat_intro" : "heat_intro_open", { ambient: num("heat.ambient_c", "celsius"), inside: num("heat.inside_c", "celsius") })),
    card(
      el("p", null, say("heat_board"), colon(), el("strong", null, num("heat.board_c", "celsius")), " ", bound(brackets(limit("heat.limit_c", "celsius")), over), " ",
        stage && el("button", { type: "button", class: "link", on: { click: () => (showHeat(true), document.getElementById("device").scrollIntoView()) } }, say("show_on_device"))),
      heat.parts.length ? longTable("heat", heads, heat.parts.map(row)) : el("p", { class: "muted" }, say("heat_none"))),
  ];
}

function railsView() {
  const { rails } = DATA;
  return [
    el("h3", null, say("rails_title"), " ", estimate()), el("p", { class: "intro" }, say(rails.length ? "rails_intro" : "rails_none")),
    rails.length > 0 && card(table([["supply_line"], ["carries", "r"], ["loses", "r"], ["at_pin"], ["reserve", "r"], ["of_limit", "bar-cell"]], rails.map((r, i) => [
      netName(r.net), num(`rails.${i}.amps`, "amps"), [r.spare_volts != null && r.worst_volts > r.spare_volts && icon("bad"), num(`rails.${i}.worst_volts`, "volts")], raw(`rails.${i}.pin`),
      r.spare_volts == null ? el("span", { class: "muted" }, say("none_stated")) : num(`rails.${i}.spare_volts`, "volts"), meter(r.worst_volts, r.spare_volts),
    ])))];
}

function emissionsView() {
  const { emissions, runs } = DATA;
  return [
    el("h3", null, say("emissions_title"), " ", estimate()),
    el("p", { class: "intro" }, say(emissions.length ? "emissions_intro" : runs.length ? "emissions_quiet" : "emissions_none")),
    // Decibels tell the ratio of two fields: 20 of them are a factor of ten.
    emissions.length > 0 && card(longTable("emissions", [["signal"], ["frequency", "r"], ["level", "r"], ["limit_head", "r"], ["of_limit", "bar-cell"]], emissions.map((e, i) => [
      netName(e.net), num(`emissions.${i}.hertz`, "hertz"), [e.dbuv_per_m > e.limit_dbuv_per_m && icon("bad"), num(`emissions.${i}.dbuv_per_m`, "decibel")],
      num(`emissions.${i}.limit_dbuv_per_m`, "decibel"), meter(10 ** ((e.dbuv_per_m - e.limit_dbuv_per_m) / 20), 1),
    ])))];
}

// ---------------------------------------------------------------------------
// Attacks

// From best to worst.
const VERDICT_ICONS = { unharmed: "good", recovered: "good", unknown: "warning", shifted: "warning", stuck: "warning", damaged: "bad" };

/** The kinds of attacks that have a name in words, those first that need the least
 *  explanation. */
const KINDS = [
  "esd", "reverse-polarity", "supply", "power-loss", "miswire", "operator", "temperature", "ripple", "serial", "bus", "stimulus", "tolerance",
];

/** "sparks, bad supplies, failing power and more, on the simulated device" */
function attacksTold() {
  const tried = DATA.attacks.map((k) => k.name);
  const names = KINDS.filter((k) => tried.includes(k)).slice(0, 3).map((k) => words(`short_${keyOf(k)}`));
  if (!names.length) return say("attacks_note_plain");
  const list = (all) => all.join(enumeration());
  const kinds = tried.length > names.length ? say("list_more", { list: list(names) })
    : names.length > 1 ? say("list_last", { list: list(names.slice(0, -1)), last: names.at(-1) }) : names;
  return say("attacks_note", { kinds });
}

function attacksSection() {
  const { attacks, facts } = DATA;
  if (!attacks.length) return section("attacks", "attacks_title", null, empty("attacks_none"));
  const verdict = (v, ok = true) => el("span", { class: "result" }, icon(ok ? VERDICT_ICONS[v] : v === "damaged" ? "bad" : "warning"), say(`verdict_${v}`));
  // Said once for a kind if all of it may end the same way.
  const bearable = (a, k) => !k.tolerated && [" ", el("span", { class: "muted small" }, say("tolerated_here", { verdict: words(`verdict_${a.tolerated}`) }))];
  const kinds = attacks.map((k, i) => {
    const path = `attacks.${i}`;
    const known = KINDS.includes(k.name);
    const borne = !k.stood.harmful;
    if (!borne) state.open.add(path);
    /** Where each finding is shown in full. */
    const first = new Map();
    return fold(path, el("span", { class: "kind" },
      el("span", { class: "title" }, el("strong", null, known ? say(`kind_${keyOf(k.name)}`) : raw(`${path}.name`)), known && el("span", { class: "muted small" }, raw(`${path}.name`))),
      el("span", { class: "cell" }, el("span", { class: "muted small" }, say("survived")), el("span", null, icon(!borne ? "bad" : k.stood.unjudged ? "warning" : "good"), share(`${path}.stood`))),
      el("span", { class: "cell" }, el("span", { class: "muted small" }, say("worst")), verdict(k.worst, borne)),
      el("span", { class: "cell" }, el("span", { class: "muted small" }, say("tolerated")), el("span", null, say(k.tolerated ? `verdict_${k.tolerated}` : "tolerated_varies")))),
    el("ul", { class: "attacks" }, k.attacks.map((a, j) => {
      const at_ = `${path}.attacks.${j}`;
      const [fresh, again] = [[], new Set()];
      a.findings.forEach((f, n) => {
        const key = JSON.stringify(f);
        if (first.has(key)) return again.add(first.get(key));
        first.set(key, at_);
        fresh.push(n);
      });
      return el("li", null,
        el("p", null, el("span", null, raw(`${at_}.name`), bearable(a, k)), " ", verdict(a.verdict, !worse(a.verdict, a.tolerated))),
        fresh.length > 0 && findings(`${at_}.findings`, fresh),
        [...again].map((p) => el("p", { class: "again muted small" }, say("found_again", { name: raw(`${p}.name`, { class: "name" }) }))),
        (fresh.length > 0 || worse(a.verdict, a.tolerated)) && el("p", { class: "muted small" }, say("repeat"), space(), raw(`${at_}.reproduce`, { class: "name" })));
    })));
  });
  const intro = say("attacks_intro", {
    attacks: many("n_attacks", facts.attacks.all, { n: num("facts.attacks.all", "count") }),
    kinds: many("n_kinds", attacks.length, { n: count("attacks") }),
  });
  const seen = (v) => v !== "unknown" || attacks.some((k) => k.attacks.some((a) => a.verdict === v));
  return section("attacks", "attacks_title", intro,
    el("dl", { class: "meanings" }, Object.keys(VERDICT_ICONS).filter(seen).map((v) => el("div", null, el("dt", null, icon(VERDICT_ICONS[v]), say(`verdict_${v}`)), el("dd", null, say(`verdict_${v}_means`))))),
    el("div", { class: "card kinds" }, kinds));
}

const worse = (a, b) => Object.keys(VERDICT_ICONS).indexOf(a) > Object.keys(VERDICT_ICONS).indexOf(b);

// ---------------------------------------------------------------------------
// Cost

/** The names that the cost report uses, in words for everybody; `undefined` for
 *  one that is new. */
function costName(what) {
  const key = what === null ? "cost_parts" : `cost_of_${keyOf(what)}`;
  return key in TEXTS.en ? say(key) : undefined;
}

function costSection() {
  const { cost, parts } = DATA;
  if (!cost) return section("cost", "cost_title", null, empty("cost_none"));
  const most = Math.max(...cost.items.map((x) => x.usd), 1e-9);
  const item = (x, i) => el("li", null,
    el("span", { class: "label" }, costName(x.what) ?? raw(`cost.items.${i}.what`)),
    el("span", { class: "bar-track" }, el("i", { style: { width: `${(100 * x.usd) / most}%` } })),
    el("span", { class: "value" }, num(`cost.items.${i}.usd`, "usd")),
    el("span", { class: "muted share" }, num(`cost.items.${i}.percent`, "percent")),
    x.basis && el("span", { class: "muted small basis" }, raw(`cost.items.${i}.${lang === "zh" && x.basis_zh ? "basis_zh" : "basis"}`)));
  /** Names the designators if the factory fits the others of the line. */
  const mark = (l, path) => l.own.length > 0 && [" ", el("span", { class: "badge" },
    l.own.length < l.refdes.length && [l.own.map((_, k) => [k ? ", " : "", raw(`${path}.own.${k}`)]), colon()], say(l.source.owned ? "owned_mark" : "own_mark"))];
  const line = (l, i) => {
    const path = `cost.lines.${i}`;
    return { cells: [
      l.refdes.map((_, k) => [k ? ", " : "", raw(`${path}.refdes.${k}`)]),
      [raw(`${path}.description`), l.text && [" ", el("strong", null, raw(`${path}.text`))], mark(l, path)],
      [raw(`${path}.source.maker`), " ", raw(`${path}.source.mpn`, { class: "whole" })],
      l.source.lcsc ? raw(`${path}.source.lcsc`, { class: "whole" }) : "\u2013",
      num(`${path}.count`, "count"), num(`${path}.buy`, "count"),
      l.unit_usd == null ? el("span", { class: "bad" }, say("unknown_price")) : num(`${path}.unit_usd`, "price"),
      l.each_usd == null ? "\u2013" : num(`${path}.each_usd`, "price"),
    ] };
  };
  return section("cost", "cost_title", many("cost_intro", cost.quantity, { n: num("cost.quantity", "count") }),
    card(
      el("p", { class: "sum" }, el("strong", { class: "big" }, num("cost.each_usd", "usd")), " ", bound(limit("cost.limit_usd", "usd"), broken("cost"))),
      cost.unpriced > 0 && el("p", null, unpriced("cost.unpriced")),
      el("ul", { class: "bars" }, cost.items.map(item)),
      el("p", { class: "muted small" }, say("cost_not"), space(), cost.as_of && say("as_of", { day: num("cost.as_of", "day") }))),
    el("h3", null, say("bom_title")),
    card(table([["bom_places"], ["bom_what"], ["bom_number"], ["bom_supplier"], ["bom_count", "r"], ["bom_buy", "r"], ["bom_unit", "r"], ["bom_line", "r"]], cost.lines.map(line), { class: "stack bom" })));
}

// ---------------------------------------------------------------------------
// Factory test

function testSection() {
  const { test } = DATA;
  if (!test) return section("test", "test_title", null, empty("test_none"));
  const step = (s, i) => {
    const path = `test.steps.${i}`;
    const range = (how) => el("span", null, within(path, how));
    const all = (key) => s[key].map((_, k) => [k ? enumeration() : "", quote(`${path}.${key}.${k}`)]);
    const parts = {
      measure_ohms: () => ({ from: netName(s.from), to: netName(s.to), range: range("ohms") }),
      measure_plugs: () => ({ what: raw(`${path}.name`, { class: "name" }), range: range("ohms") }),
      measure_drop: () => ({ net: netName(s.net), range: range("volts") }),
      measure_farads: () => ({ net: netName(s.net), range: range("farads") }),
      power: () => ({ net: netName(s.net), volts: num(`${path}.volts`, "volts"), amps: num(`${path}.limit_amps`, "amps") }),
      measure_volts: () => ({ net: netName(s.net), range: range("volts") }),
      measure_supply_amps: () => ({ range: range("amps") }),
      flash: () => ({ image: raw(`${path}.image`, { class: "name" }) }),
      expect: () => ({ text: s.numbers?.length ? quoteRanges(`${path}.text`, `${path}.numbers`) : quote(`${path}.text`), seconds: num(`${path}.within_seconds`, "seconds") }),
      send: () => ({ text: quote(`${path}.text`) }),
      operator: () => ({ prompt: raw(`${path}.${lang === "zh" && s.prompt_zh ? "prompt_zh" : "prompt"}`) }),
    }[s.do];
    return el("li", null,
      el("p", null, parts ? say(`step_${s.do}`, parts()) : raw(`${path}.name`),
        s.held != null && [space(), say("step_held", { button: raw(`parts.${s.held}.refdes`, { class: "name" }) })],
        s.after_seconds > 0 && [space(), say("step_climbs", { seconds: num(`${path}.after_seconds`, "seconds") })],
        s.numbers?.length > 0 && [space(), say("step_numbers")], s.never?.length > 0 && [space(), say("step_never", { texts: all("never") })]),
      s.finds > 0 && el("p", { class: "muted small" }, many("step_finds", s.finds, { n: num(`${path}.finds`, "count") })));
  };
  const kind = (f, i) => el("li", null,
    el("span", { class: "label" }, say(`fault_${f.kind}`)),
    el("span", { class: "bar-track whole" }, el("i", { style: { width: `${f.percent}%` } })),
    el("span", { class: "value" }, share(`test.faults.${i}`)));
  const missed = (m, i) => el("li", null, el("p", null, say(`fault_${m.kind}`), colon(), m.and
    ? say("missed_and", { a: raw(`test.missed.${i}.at`, { class: "name" }), b: raw(`test.missed.${i}.and`, { class: "name" }) })
    : raw(`test.missed.${i}.at`, { class: "name" })), m.why && el("p", { class: "muted small" }, raw(`test.missed.${i}.why`)));
  const kindOf = (m) => m.harmless ? "harmless" : m.unseen ? "unseen" : "bad";
  const slips = (kind) => test.missed.map((m, i) => kindOf(m) === kind && missed(m, i)).filter(Boolean);
  const [bad, idle, unseen] = ["bad", "harmless", "unseen"].map(slips);
  const intro = [
    test.contacts > 0 ? many("test_intro", test.contacts, { n: num("test.contacts", "count") }) : say("test_intro_none"),
    test.seconds > 0 && [space(), say("test_seconds", { time: num("test.seconds", "seconds", 2) })]];
  return section("test", "test_title", intro,
    card(el("ol", { class: "steps" }, test.steps.map(step))),
    test.notes?.length > 0 && [el("h3", null, say("test_notes")), card(findings("test.notes"))],
    test.faults.length > 0 && [
      el("h3", null, say("found_title")), el("p", { class: "intro" }, say("found_intro")),
      card(el("ul", { class: "bars found" }, test.faults.map(kind)),
        el("h3", null, say("missed_title")),
        bad.length ? missedList(bad) : el("p", { class: "muted" }, say(idle.length ? "missed_none_bad" : "missed_none")),
        unseen.length > 0 && fold("unseen", many("missed_unseen", unseen.length, { n: live(plain(unseen.length)) }), el("ul", { class: "missed" }, unseen)),
        idle.length > 0 && fold("harmless", many("missed_harmless", idle.length, { n: live(plain(idle.length)) }), el("ul", { class: "missed" }, idle)))]);
}

function missedList(items) {
  const [few, rest] = [items.slice(0, FEW + OVER), items.slice(FEW + OVER)];
  return [el("ul", { class: "missed" }, few), rest.length > 0 && fold("missed", say("more", { n: live(plain(rest.length)) }), el("ul", { class: "missed" }, rest))];
}

// ---------------------------------------------------------------------------
// Not verified

function gapsSection() {
  const item = (g, i) => {
    const path = `gaps.${i}`;
    const n = g.count != null && num(`${path}.count`, "count");
    const what = ["stage", "later"].includes(g.gap) ? say("gap_stage", { stage: el("span", null, say(`stage_${g.stage}`)) }) : say(`gap_${g.gap}`);
    const text = g.gap === "unseen" ? say("gap_unseen_do", { names: g.names }) : g.gap === "prices" ? (g.as_of ? say("gap_prices_do", { day: num(`${path}.as_of`, "day") }) : say("gap_prices_undated"))
      : many(g.attacked === false ? "gap_situations_only" : `gap_${g.gap}_do`, g.count, { n });
    return el("li", null, el("strong", null, what), el("p", null, text));
  };
  return section("gaps", "gaps_title", say("gaps_intro"), el("ul", { class: "gaps" }, DATA.gaps.map(item)));
}
