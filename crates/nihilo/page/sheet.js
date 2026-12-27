// Which board the sheets about boards are about, and what is known of it.

import { derived, h } from "./kit/core.js";
import { Select } from "./kit/widgets.js";
import { T } from "./kit/words.js";
import { nodeName, report, scene, tree, view } from "./store.js";

/** The boards of the scene, as nodes of the tree where they have one: a device is its only board. */
const boards = derived(() => {
  const nodes = [...tree().values()].filter((n) => n.at?.board !== undefined && n.at.part === undefined);
  return scene().boards.map((_, i) => nodes.find((n) => n.at.board === i) ?? null);
});
export const board = derived(() => Math.min(view.board(), Math.max(boards().length - 1, 0)));
export const model = derived(() => scene().models[scene().boards[board()]?.model]);
/** What the stages have found out about it, or nothing. */
export const about = derived(() => report()?.[board()] ?? null);
/** The board for which the scene stands while a sheet about boards is open. */
export const alone = derived(() => (["board", "heat"].includes(view.tab()) && scene().boards.length > 0 ? board() : null));
/** Nodes of the tree by the number of their part, on this board. */
export const partNodes = derived(() => new Map([...tree().values()].filter((n) => n.at?.board === board() && n.at.part !== undefined).map((n) => [n.at.part, n])));

export const Which = () => () => boards().length > 1 && h(Select, { class: "whole", label: T("board"), of: () => String(board()), on: (i) => (view.net.set(null), view.board.set(Number(i))), all: () => boards().map((n, i) => [String(i), n ? nodeName(n) : String(i + 1)]) });
