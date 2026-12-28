// A page that `nihilo dev` serves keeps up with the source: whatever has been built anew is fetched and put in its place, and
// what somebody looks at and has done stays. docs/DEV.md has the messages.

import { cell, effect } from "./kit/core.js";
import { blocks, change, found, from, now, own, served, wireAt } from "./store.js";

/** The simulation comes last: it needs what the others say. */
const ORDER = ["about", "words", "arranged", "scene", "what", "report", "own"];

/** Letters of the board on a cable that are kept. */
const SAID = 20000;

/** Whether somebody is there who writes notes down, and how he is asked to: `{ add }` or `{ drop: number }`. */
export const secretary = cell(null);
/** Writes `view.toml` for whoever arranges the page, and returns why it did not go, or null. */
export const clerk = cell(null);

export function follow() {
  if (!served) return;
  const wire = new WebSocket(wireAt());
  /** `newest`: the last change that was told of. */
  let count = 0, newest = 0, turn = Promise.resolve();
  const waiting = new Map();
  const ask = (request) => new Promise((done) => { waiting.set(++count, done), wire.send(JSON.stringify({ ...request, id: count })); });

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
  const HEARS = {
    real,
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
  wire.onopen = () => (ask({ do: "listen" }), notes({}), secretary.set(() => notes), clerk.set(() => writes));
  wire.onmessage = ({ data }) => {
    // Rows and pictures are for whoever has asked for them.
    if (typeof data !== "string") return;
    const said = JSON.parse(data);
    if (said.protocol) {
      if (said.check) complains(said.check);
      old.set(said.old);
      if (said.real) real(said.real);
      if (said.page !== null) next(() => fetches(null));
    } else if (said.told) HEARS[said.told]?.(said);
    else waiting.get(said.id)?.(said), waiting.delete(said.id);
  };
  wire.onclose = () => (now.gone.set(true), secretary.set(null), clerk.set(null));
}
