// Which board the sheets about boards are about, and what is known of it.

import { derived, h } from "./kit/core.js";
import { Select } from "./kit/widgets.js";
import { T, behind, wordOf } from "./kit/words.js";
import { called, nodeName, report, scene, tree, view } from "./store.js";

/** The boards of the scene, as nodes of the tree where they have one: a device is its only board. */
const boards = derived(() => {
  const nodes = [...tree().values()].filter((n) => n.at?.board !== undefined && n.at.part === undefined);
  return scene().boards.map((_, i) => nodes.find((n) => n.at.board === i) ?? null);
});
export const board = derived(() => Math.min(view.board(), Math.max(boards().length - 1, 0)));
export const model = derived(() => scene().models[scene().boards[board()]?.model]);
/** Before what a board costs whose parts stand in rows: parts on both sides and more holes only add to it. */
export const least = () => (model()?.routed === false ? "\u2265\u00a0" : "");
/** What the stages have found out about it, or nothing. */
export const about = derived(() => report()?.[board()] ?? null);
/** The board for which the scene stands while a sheet about boards is open. */
export const alone = derived(() => (["board", "heat"].includes(view.tab()) && scene().boards.length > 0 ? board() : null));
/** Nodes of the tree by the number of their part, on this board. */
export const partNodes = derived(() => new Map([...tree().values()].filter((n) => n.at?.board === board() && n.at.part !== undefined).map((n) => [n.at.part, n])));

/** What somebody calls a part who does not know the source: its name if there is a translation, else what it is, `Regulator AP2112K-3.3TRG1`. */
export function partName(p) {
  if (called(p.path) !== p.path) return called(p.path);
  const kind = wordOf("classes", p.class), which = p.value ?? p.mpn ?? "";
  return kind ? behind(kind, which || p.type) : which || p.type;
}

export const Which = () => () => boards().length > 1 && h(Select, { class: "whole", label: T("board"), of: () => String(board()), on: (i) => (view.net.set(null), view.board.set(Number(i))), all: () => boards().map((n, i) => [String(i), n ? nodeName(n) : String(i + 1)]) });
