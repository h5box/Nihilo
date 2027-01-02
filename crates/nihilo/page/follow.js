// A page that `nihilo dev` serves keeps up with the source: whatever has been built anew is fetched and put in its place, and
// what somebody looks at and has done stays. docs/DEV.md has the messages.

import { cell, effect } from "./kit/core.js";
import { PROTOCOL, later } from "./wire.js";
import { t } from "./kit/words.js";
import { blocks, change, found, from, now, own, served, wireAt } from "./store.js";

/** The simulation comes last: it needs what the others say. */
const ORDER = ["about", "words", "arranged", "scene", "what", "report", "judged", "own"];

/** Letters of the board on a cable that are kept. */
const SAID = 20000;

/** Whether somebody is there who writes notes down, and how he is asked to: `{ add }` or `{ drop: number }`. */
export const secretary = cell(null);
/** Writes `view.toml` for whoever arranges the page, and returns why it did not go, or null. */
export const clerk = cell(null);

/** The button for the board on the cable, on the computer that has it: `hold(yes)`, and while it is held `order(text)` and `sets({ name: number })`. */
export const button = cell(null);
/** Milliseconds between two signs that somebody holds it. After 250 without one `nihilo dev` lets go. */
const SIGNS = 100;
/** Milliseconds by which a sign may be late, and how long it counts that one was: a picture in space takes a quarter of a second without a graphics card. */
const LATE = 50, COUNTS = 10000;

export function follow() {
  if (!served) return;
  let wire = null, tries = 0;
  /** `newest`: the last change that was told of. */
  let count = 0, newest = 0, turn = Promise.resolve();
  const waiting = new Map();
  const cut = () => ({ error: [{ message: t("gone") }] });
  const ask = (request) => (wire.readyState === 1 ? new Promise((done) => { waiting.set(++count, done), wire.send(JSON.stringify({ ...request, id: count })); }) : Promise.resolve(cut()));

  /** Puts these blocks in their places: `has` as the message has it, or everything that differs. */
  async function fetches(has) {
    const names = has?.filter((name) => name in blocks);
    if (names && !names.length && !has.includes("module")) return;
    const { page } = await ask({ do: "page", ...(names?.length ? { blocks: names } : {}) });
    if (!page) return;
    const differs = (name) => name in page && (page[name] !== null || name === "arranged") && JSON.stringify(page[name]) !== JSON.stringify(blocks[name].peek());
    // One that is as it was stays: a scene to be drawn anew takes a while without a graphics card.
    const some = ORDER.filter(differs);
    // What moves in a page is settled when it is opened. One that came before its simulation begins anew with it.
    if (from.peek() !== "wire" && !own.peek() && some.includes("own")) return location.reload();
    const another = has ? has.includes("module") : some.includes("own");
    if (another && !some.includes("own")) some.push("own");
    const module = another ? await fetch(served + "module").then((r) => (r.ok ? r.arrayBuffer() : null)) : null;
    for (const name of some) await change(name, name === "arranged" ? page[name] : page[name] ?? blocks[name].peek(), name === "own" && module ? new Uint8Array(module) : undefined);
  }
  /** One after the other, in the order in which they were told. */
  const next = (f) => (turn = turn.then(f).catch((e) => console.error(e)));
  const complains = ({ diagnostics }) => found.set(diagnostics.filter((d) => d.severity !== "note"));
  // What of all this is of an older source. A page that computes its own simulation has nothing newer than itself; what the wire tells is
  // of the newest source long before the board is laid out and verified.
  const old = cell({ runs: false, page: false });
  effect(() => { const wired = from() === "wire", { runs, page } = old(); now.stale.set(wired ? runs : page), now.behind.set(wired && page); });
  const runs = ({ round }) => { if (round >= newest) old.set({ ...old.peek(), runs: false }); };
  const real = (said) => {
    // Whatever has begun anew says other things.
    if (said.is !== "here" || now.real.peek()?.is !== "here") now.said.set("");
    now.real.set(said), now.measured.set(said.values);
  }, words = new TextDecoder();
  const why = ({ error }) => error?.map((e) => `${e.message}. ${e.help ?? ""}`).join(" ") ?? "";
  // What has become of an order and why the button counts no more are two things, and the one may come right after the other.
  const unsent = (said) => now.unsent.set(why(said));
  function buttoned(hand) {
    let press = 0, signs = null, last = performance.now(), late = -Infinity;
    // Whether this page keeps time is known before somebody presses.
    setInterval(() => {
      const at = performance.now();
      if (at - last > SIGNS + LATE && !document.hidden) (late = at), signs !== null && now.resting.set(true);
      last = at;
    }, SIGNS);
    const lets_go = () => { if (signs !== null) clearInterval(signs), (signs = null), ask({ do: "let_go" }), now.resting.set(false); };
    const sign = (begins = false) => {
      const of = press;
      // What is said of a press that is over says nothing of the next.
      return ask({ do: "hold", hand, press, begins }).then((said) => said.error && of === press && signs !== null && (lets_go(), now.spent.set(why(said))));
    };
    const holds = () => { if (signs === null) now.resting.set(performance.now() - late < COUNTS), (press += 1), now.unsent.set(""), now.spent.set(""), (signs = setInterval(() => sign(), SIGNS)), sign(true); };
    // Nobody looks at a page that is behind another one.
    document.addEventListener("visibilitychange", () => document.hidden && lets_go());
    addEventListener("pagehide", lets_go), addEventListener("blur", lets_go);
    const hex = (text) => [...new TextEncoder().encode(text)].map((b) => b.toString(16).padStart(2, "0")).join("");
    return { cut: lets_go, hold: (yes) => (yes ? holds() : lets_go()), order: (text) => ask({ do: "order", send: hex(text) }).then(unsent), sets: (numbers) => ask({ do: "order", numbers }).then(unsent) };
  }
  let mine = null;
  const HEARS = {
    real,
    "real-order": unsent,
    "real-says": ({ values }) => now.measured.set(values),
    "real-heard": ({ heard }) => now.said.set((now.said.peek() + words.decode(Uint8Array.from(heard.match(/../g) ?? [], (b) => parseInt(b, 16)), { stream: true })).slice(-SAID)),
    notes: ({ notes }) => now.notes.set(notes),
    changed: ({ round, old: is }) => { newest = round, old.set(is); },
    check: complains,
    // Without a new page the old one is of a source that is gone.
    failed: (said) => { complains(said), said.round >= newest && old.set({ runs: true, page: true }); },
    new: runs,
    same: runs,
    // Putting one in its place takes a while. If something has been saved meanwhile, that one is old, too.
    page: ({ round, has, lacks }) =>
      next(() => fetches(has)).then(() => {
        const lacking = lacks.includes("layout") || (from.peek() !== "wire" && lacks.includes("own"));
        if (round >= newest) old.set({ ...old.peek(), page: lacking });
      }),
  };
  const notes = async (request) => { const said = await ask({ do: "notes", ...request }); said.notes && now.notes.set(said.notes); };
  const writes = async (text) => { const said = await ask({ do: "arrange", text }); return said.error ? said.error.map((d) => d.message).join(" ") : null; };
  const hears = ({ data }) => {
    // Rows and pictures are for whoever has asked for them.
    if (typeof data !== "string") return;
    const said = JSON.parse(data);
    if (said.protocol) {
      // The numbers say so as well, above the picture.
      if (said.protocol !== PROTOCOL) return (wire.onclose = null), ends(), wire.close();
      (tries = 0), now.gone.set(false);
      if (said.check) complains(said.check);
      old.set(said.old);
      if (said.real) {
        real(said.real);
        fetch(`${served}hand`).then((r) => (r.ok ? r.text() : null)).then((hand) => hand && button.set((mine ??= buttoned(hand))));
      }
      if (said.page !== null) next(() => fetches(null));
    } else if (said.told) HEARS[said.told]?.(said);
    else waiting.get(said.id)?.(said), waiting.delete(said.id);
  };
  const ends = () => {
    // Nobody knows whether the finger is still there once there is a connection again: the button has to be pressed anew.
    mine?.cut();
    button.set(null), now.gone.set(true), secretary.set(null), clerk.set(null);
    for (const answer of waiting.values()) answer(cut());
    waiting.clear();
  };
  const joins = () => {
    wire = new WebSocket(wireAt());
    wire.onopen = () => (ask({ do: "listen" }), notes({}), secretary.set(() => notes), clerk.set(() => writes));
    wire.onmessage = hears;
    wire.onclose = () => (ends(), later(tries++, joins));
  };
  joins();
}
