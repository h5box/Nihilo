// Values that tell who reads them, and elements made of them.
//
//   const count = cell(0);
//   const node = h("button", { onClick: () => count.set((n) => n + 1) }, () => `pressed ${count()} times`);
//
// Whatever is a function in the place of a child or of an attribute is worked out again when a cell that it read has changed, and
// nothing else is touched: no page is drawn anew, and what has the focus keeps it.

// ------------------------------------------------------------------- values

/** Who is reading at the moment, and to whom what is made now belongs. */
let reader = null, owner = null;
/** Effects that have to run, in the order in which they were made: what holds others comes before them. */
let waiting = [], asked = false, count = 0;
/** Rounds in which effects change what effects read, before somebody has made a circle. */
const ROUNDS = 100;

const watch = (source) => {
  if (!reader || reader.reads.has(source)) return;
  reader.reads.set(source, source.version);
  source.readers.add(reader);
};
const forget = (node) => {
  for (const source of node.reads.keys()) source.readers.delete(node);
  node.reads.clear();
};
/** Runs `f` and remembers what it reads. */
function reading(node, f) {
  forget(node);
  const [was, had] = [reader, owner];
  [reader, owner] = [node, node.made ? node : owner];
  try { return f(); } finally { [reader, owner] = [was, had]; }
}
/** Whether something that it read is another now. */
const outdated = (node) => { for (const [source, version] of node.reads) if (source.now() !== version) return true; return false; };

/** A value that can be changed: `x()` reads it, `x.set(value)` or `x.set((old) => value)` changes it, `x.peek()` reads it unseen. */
export function cell(value) {
  const source = { version: 0, readers: new Set(), now: () => source.version };
  const x = () => (watch(source), value);
  x.peek = () => value;
  /** What is in it has changed, though it is the same object. */
  x.touch = () => { source.version++; for (const r of [...source.readers]) r.stale(); };
  x.set = (next) => {
    if (typeof next === "function") next = next(value);
    if (Object.is(next, value)) return;
    value = next;
    x.touch();
  };
  return x;
}

/** A value that follows from others. It is worked out when somebody asks, and once. */
export function derived(f) {
  let value, dirty = true;
  const node = {
    version: 0, readers: new Set(), reads: new Map(),
    stale() { if (!dirty) { dirty = true; for (const r of [...node.readers]) r.stale(); } },
    now() {
      if (dirty && (!node.reads.size || outdated(node))) {
        const next = reading(node, f);
        if (!Object.is(next, value) || !node.version) (value = next), node.version++;
      }
      dirty = false;
      return node.version;
    },
  };
  const x = () => { node.now(); watch(node); return value; };
  x.peek = () => (node.now(), value);
  return x;
}

/** Runs `f` now, and again whenever something that it read has changed. Returns what ends it. */
export function effect(f) {
  const node = {
    order: ++count, reads: new Map(), made: [], gone: false,
    stale() { if (!node.queued && !node.gone) (node.queued = true), waiting.push(node), ask(); },
    run() { clear(node); reading(node, f); },
    end() { (node.gone = true), clear(node), forget(node); },
  };
  owner?.made.push(node.end);
  node.run();
  return node.end;
}
const clear = (node) => { for (const end of node.made.splice(0).reverse()) end(); };
/** To be called when that is taken away to which what is made now belongs. */
export const leaving = (f) => void owner?.made.push(f);

function ask() {
  if (asked) return;
  asked = true;
  queueMicrotask(settle);
}
/** Runs at once what waits for the end of this turn: for tests, and before something is measured. */
export function settle() {
  try {
    for (let round = 0; waiting.length; round++) {
      if (round > ROUNDS) throw new Error("effects change what they read themselves");
      for (const node of waiting.splice(0).sort((a, b) => a.order - b.order)) {
        node.queued = false;
        if (node.gone || !outdated(node)) continue;
        // One that fails must not keep the others from running.
        try { node.run(); } catch (e) { console.error(e); }
      }
    }
  } finally { asked = false; waiting = []; }
  for (const f of settled) f();
}
/** Called whenever effects have run: something is another now. */
export const settled = new Set();
/** Reads without being told of changes. */
export function unseen(f) {
  const was = reader;
  reader = null;
  try { return f(); } finally { reader = was; }
}
/** Makes something that belongs to nobody until it is ended: `[what f returned, end]`. */
export function apart(f) {
  const node = { reads: new Map(), made: [] }, [was, had] = [reader, owner];
  [reader, owner] = [null, node];
  try { return [f(), () => clear(node)]; } finally { [reader, owner] = [was, had]; }
}

// ------------------------------------------------------------------- elements

const SVG = new Set(["svg", "path", "line", "circle", "g", "rect", "polyline", "text"]);
/** What a node has as a property and not as an attribute. */
const PROPERTIES = new Set(["value", "checked", "open", "disabled", "hidden", "scrollTop"]);

/** An element, or what a component makes: `h(Slider, { of: x }, "text")` calls `Slider({ of: x, children: ["text"] })`. Text only ever
 *  becomes text, never markup. */
export function h(tag, props, ...children) {
  if (typeof tag === "function") return unseen(() => tag({ ...props, children }));
  const node = SVG.has(tag) ? document.createElementNS("http://www.w3.org/2000/svg", tag) : document.createElement(tag);
  for (const [name, value] of Object.entries(props ?? {})) {
    if (name.startsWith("on")) node.addEventListener(name.slice(2).toLowerCase(), value);
    else if (name === "ref") value?.(node);
    else if (typeof value === "function") effect(() => give(node, name, value()));
    else give(node, name, value);
  }
  add(node, children);
  return node;
}

function give(node, name, value) {
  if (name === "class") node.setAttribute("class", typeof value === "object" ? Object.entries(value ?? {}).filter(([, on]) => on).map(([c]) => c).join(" ") : value);
  else if (name === "style") for (const [k, v] of Object.entries(value)) node.style.setProperty(k, v);
  else if (PROPERTIES.has(name) && name in node && node.tagName !== "OPTION") { if (node[name] !== value) node[name] = value; }
  else if (value == null || value === false) node.removeAttribute(name);
  else node.setAttribute(name, value === true ? "" : value);
}

/** Puts children behind each other: nodes, text, lists of them, functions that return any of these. */
export function add(parent, children, before = null) {
  for (const child of Array.isArray(children) ? children : [children]) {
    if (child == null || child === false || child === true) continue;
    if (Array.isArray(child)) add(parent, child, before);
    else if (child instanceof Node) parent.insertBefore(child, before);
    else if (child.into) child.into(parent, before);
    else if (typeof child === "function") place(parent, before, child);
    else parent.insertBefore(document.createTextNode(String(child)), before);
  }
}

/** Where a function stands among its neighbours: all between two marks is its own. */
function place(parent, before, f) {
  const [from, to] = [document.createTextNode(""), document.createTextNode("")];
  parent.insertBefore(from, before), parent.insertBefore(to, before);
  let text = null;
  effect(() => {
    const next = f();
    if (typeof next === "string" || typeof next === "number") {
      if (text) return void (text.data !== String(next) && (text.data = next));
      empty(from, to);
      return to.parentNode.insertBefore((text = document.createTextNode(next)), to);
    }
    text = null;
    empty(from, to);
    add(to.parentNode, next, to);
  });
}
function empty(from, to) { while (from.nextSibling !== to) from.nextSibling.remove(); }

/** One of two, made anew only when `cond` turns from yes to no. */
export function when(cond, yes, no = () => null) {
  const on = derived(() => !!cond());
  return () => (on() ? unseen(yes) : unseen(no));
}

/** One node for each of a list. It stays the same node as long as its key is there, wherever that stands, and gets its item as a cell. */
export function each(list, key, view) {
  return {
    into(parent, before) {
      const end = document.createTextNode("");
      parent.insertBefore(end, before);
      let known = new Map();
      leaving(() => known.forEach((k) => k.end()));
      effect(() => {
        const next = new Map(), items = list();
        unseen(() => {
          for (const item of items) {
            const k = key(item), was = known.get(k);
            if (next.has(k)) throw new Error(`two with the key ${k}`);
            if (was) known.delete(k), was.item.set(() => item), next.set(k, was);
            else {
              const of = cell(item), [node, finish] = apart(() => view(of));
              next.set(k, { node, item: of, end: finish });
            }
          }
          for (const k of known.values()) k.node.remove(), k.end();
          // From the end to the beginning, and only what does not stand there already.
          let after = end;
          for (const k of [...next.values()].reverse()) {
            if (k.node.nextSibling !== after) end.parentNode.insertBefore(k.node, after);
            after = k.node;
          }
          known = next;
        });
      });
    },
  };
}

/** Puts something into a node that is there. Returns what takes it away again. */
export function mount(node, f) {
  const [, end] = apart(() => add(node, f()));
  return () => (end(), node.replaceChildren());
}

// ------------------------------------------------------------------- places for more

/** A list to which any file adds its own, each with an `id` and an `order`: `panels.add({ .. })`. */
export function registry() {
  const all = cell([]);
  const list = () => all();
  list.add = (item) => {
    if (all.peek().some((o) => o.id === item.id)) throw new Error(`two with the name ${item.id}`);
    all.set((old) => [...old, item].sort((a, b) => a.order - b.order));
    return () => all.set((old) => old.filter((o) => o !== item));
  };
  return list;
}
