// What everything else is built with: the data, elements, numbers in the
// reader's language, and the reader of packed lists.

const DATA = JSON.parse(document.getElementById("data").textContent);

/** What lies at `runs.0.devices.1.supply` in the data. */
const at = (path) => path.split(".").reduce((o, key) => (o == null ? undefined : o[key]), DATA);

// ---------------------------------------------------------------------------
// Elements. Texts only ever become text, never markup.

function make(node, props, children) {
  for (const [name, value] of Object.entries(props ?? {})) {
    if (value == null || value === false) continue;
    if (name === "on") for (const [event, f] of Object.entries(value)) node.addEventListener(event, f);
    else if (name === "style") for (const [k, v] of Object.entries(value)) node.style.setProperty(k, v);
    else if (name === "value" || name === "checked" || name === "open") node[name] = value;
    else node.setAttribute(name, value === true ? "" : value);
  }
  node.append(...children.flat(Infinity).filter((c) => c != null && c !== false));
  return node;
}

/** Gives a node other children. */
const put = (node, ...children) => (node.replaceChildren(), make(node, null, children));

const el = (tag, props, ...children) => make(document.createElement(tag), props, children);
const svg = (tag, props, ...children) => make(document.createElementNS("http://www.w3.org/2000/svg", tag), props, children);

/** Control characters as symbols one can see; those that turn the direction of
 *  writing would show something else than what is there. */
function visible(text) {
  return String(text).replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, (c) => {
    const code = c.charCodeAt(0);
    return code < 0x20 ? String.fromCharCode(0x2400 + code) : code === 0x7f ? "\u2421" : "\ufffd";
  });
}

// ---------------------------------------------------------------------------
// Language

const LOCALES = { en: "en-US", zh: "zh-CN" };
let lang = "en";

/** The sentence for `key`; `{name}` in it gives way to what `parts` has. */
function say(key, parts = {}) {
  const text = TEXTS[lang][key] ?? TEXTS.en[key];
  if (text === undefined) throw new Error(`no text for ${key}`);
  const out = text.split(/\{(\w+)\}/).map((s, i) => (i % 2 ? parts[s] ?? `{${s}}` : s));
  // Chinese puts a space beside Latin letters and digits, not beside its own.
  for (let i = 1; lang === "zh" && i < out.length; i += 2) {
    const inner = textOf(out[i]);
    if (HAN.test(inner.at(0))) out[i - 1] = out[i - 1].trimEnd();
    if (HAN.test(inner.at(-1))) out[i + 1] = out[i + 1].trimStart();
  }
  return out.filter((s) => s !== "");
}

const HAN = /\p{Script=Han}/u;
const textOf = (p) => (Array.isArray(p) ? p.map(textOf).join("") : p instanceof Node ? p.textContent : String(p));

/** The same where only text can go. */
const words = (key, parts) => textOf(say(key, parts));

/** English tells one from many. */
const many = (key, count, parts) => say(count === 1 && `${key}_1` in TEXTS[lang] ? `${key}_1` : key, parts);

const has = (key) => key in TEXTS.en;

/** The name that something has in a report as a part of the name of a text. */
const keyOf = (name) => name.toLowerCase().replace(/\W+/g, "_");

// ---------------------------------------------------------------------------
// Numbers

const formats = new Map();
function plain(value, options = {}) {
  const key = lang + JSON.stringify(options);
  if (!formats.has(key)) formats.set(key, new Intl.NumberFormat(LOCALES[lang], options));
  return formats.get(key).format(value);
}

const PREFIXES = [[1e9, "G"], [1e6, "M"], [1e3, "k"], [1, ""], [1e-3, "m"], [1e-6, "\u00b5"], [1e-9, "n"], [1e-12, "p"]];

/** `0.0284` amperes as `28.4 mA`. */
function si(value, unit, digits = 3) {
  const size = Math.abs(value);
  const [scale, prefix] = size === 0 ? [1, ""] : PREFIXES.find(([s]) => size >= s * 0.9995) ?? PREFIXES.at(-1);
  return `${plain(value / scale, { maximumSignificantDigits: digits })}\u00a0${prefix}${unit}`;
}

const SHOW = {
  count: (v) => plain(v),
  usd: (v) => plain(v, { style: "currency", currency: "USD", minimumFractionDigits: 2, maximumFractionDigits: Math.abs(v) < 0.1 ? 4 : 2 }),
  /** The same in a column, where digits stand under each other. */
  price: (v) => plain(v, { style: "currency", currency: "USD", minimumFractionDigits: Math.abs(v) < 0.1 ? 4 : 2, maximumFractionDigits: Math.abs(v) < 0.1 ? 4 : 2 }),
  /** Rounded down near the end: 99.97 % is not everything. */
  percent: (v) => {
    const [value, digits] = v > 99 && v < 100 ? [Math.floor(v * 10) / 10, { maximumFractionDigits: 1 }]
      : [v, v < 1 ? { maximumSignificantDigits: 2 } : { maximumFractionDigits: v < 10 ? 1 : 0 }];
    return `${plain(value, digits)}\u00a0%`;
  },
  length: (v) => plain(v, { maximumFractionDigits: 1 }),
  celsius: (v) => `${plain(v, { maximumFractionDigits: 1 })}\u00a0\u00b0C`,
  amps: (v) => si(v, "A"),
  volts: (v) => si(v, "V"),
  watts: (v) => si(v, "W"),
  ohms: (v) => si(v, "\u03a9"),
  farads: (v) => si(v, "F"),
  seconds: (v, digits) => si(v, "s", digits),
  /** A moment as exact as the steps around it. */
  exact: (v, step) => `${plain(v, { maximumFractionDigits: clamp(2 - Math.floor(Math.log10(step)), 1, 9) })}\u00a0s`,
  hertz: (v) => si(v, "Hz"),
  decibel: (v) => `${plain(v, { maximumFractionDigits: 1 })}\u00a0dB\u00b5V/m`,
  /** A moment of a run; near its beginning milliseconds tell more. */
  moment: (v) => (v > 0 && v < 0.1 ? si(v, "s", 2) : `${plain(v, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}\u00a0s`),
  bytes: (v) => (v >= 1024 ? `${plain(v / 1024, { maximumSignificantDigits: 3 })}\u00a0KiB` : `${plain(v)}\u00a0B`),
  day: (v) => new Intl.DateTimeFormat(LOCALES[lang], { dateStyle: "long", timeZone: "UTC" }).format(new Date(`${v}T00:00:00Z`)),
  /** A quantity of the source in its own unit. */
  quantity: (v, unit) => {
    if (unit === "celsius") return SHOW.celsius(v);
    if (unit === "percent") return SHOW.percent(100 * v);
    if (unit === "usd") return SHOW.usd(v);
    return unit in SYMBOLS ? si(v, SYMBOLS[unit]) : plain(v, { maximumSignificantDigits: 4 });
  },
};

const SYMBOLS = { volt: "V", ampere: "A", watt: "W", ohm: "\u03a9", farad: "F", henry: "H", second: "s", hertz: "Hz", metre: "m", joule: "J" };

/** A number of the data. It carries the place it comes from, which is how a test
 *  holds the page against the reports. */
function num(path, how, ...more) {
  const value = at(path);
  const parts = how === "quantity" && more[0] === "percent" ? 100 : null;
  return el("span", { class: "n", "data-from": path, "data-scale": parts }, value == null ? "\u2013" : SHOW[how](value, ...more));
}

/** A name or text of the data, exactly as it is there. */
const raw = (path, props) => el("span", { ...props, "data-text": path }, visible(at(path) ?? ""));

/** One word of such a text. */
const piece = (path, i) => el("span", { class: "n", "data-text": path, "data-piece": i }, visible(at(path).split(" ")[i]));

/** What depends on the reader's choices, such as the time on a slider. */
const live = (text) => el("span", { class: "n", "data-live": "" }, text);

// ---------------------------------------------------------------------------
// Packed lists: base64 around the number of bytes and an LZ4 block

function unpack(text) {
  const packed = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
  const from = new Numbers(packed);
  const out = new Uint8Array(from.next());
  let [i, o] = [from.at, 0];
  const length = (n) => {
    if (n < 15) return n;
    let more;
    do n += more = packed[i++];
    while (more === 255);
    return n;
  };
  while (i < packed.length) {
    const token = packed[i++];
    const literals = length(token >> 4);
    out.set(packed.subarray(i, i + literals), o);
    i += literals;
    o += literals;
    if (i >= packed.length) break;
    let back = o - (packed[i] | (packed[i + 1] << 8));
    i += 2;
    // Byte by byte: what is repeated may reach into what is being written.
    for (const end = o + 4 + length(token & 15); o < end; ) out[o++] = out[back++];
  }
  return out;
}

/** Whole numbers of variable length, seven bits a byte. */
class Numbers {
  constructor(bytes) {
    this.bytes = bytes;
    this.at = 0;
  }
  next() {
    let [value, scale] = [0, 1];
    for (;;) {
      const byte = this.bytes[this.at++];
      value += (byte & 127) * scale;
      if (byte < 128) return value;
      scale *= 128;
    }
  }
  signed() {
    const v = this.next();
    return v % 2 ? -(v + 1) / 2 : v / 2;
  }
}

/** The result of `make(key)`, worked out when it is first asked for. */
function once(make) {
  const known = new Map();
  return (key) => {
    if (!known.has(key)) known.set(key, make(key));
    return known.get(key);
  };
}

// ---------------------------------------------------------------------------
// The colours of the style, for what is drawn on a canvas

const ink = (name) => getComputedStyle(document.documentElement).getPropertyValue(`--${name}`).trim();
const clamp = (v, low, high) => Math.min(Math.max(v, low), high);
const still = matchMedia("(prefers-reduced-motion: reduce)");
