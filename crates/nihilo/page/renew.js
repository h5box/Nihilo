// A page that was written before its board was finished, and opened as a file, becomes the next one by itself. It may not read files: a picture beside it says by
// its size which page there is now.

import { cell, effect } from "./kit/core.js";
import { blocks, served, view } from "./store.js";
import { stage } from "./stage.js";

/** Milliseconds between two looks; so long a hand has to be away; and so long each draft stays at the least, for a new one takes a moment to appear. */
const LOOKS = 2000, AWAY = 1500, STAYS = 10000;
const KEY = `nihilo ${location.pathname}`;

/** Whether somebody has found that picture: a page that was sent to somebody else stays what it is. */
export const renews = cell(false);

/** What somebody looked at in the one before. */
function goes_on() {
  let kept = null;
  try { (kept = JSON.parse(sessionStorage.getItem(KEY))), sessionStorage.removeItem(KEY); } catch { /* A browser that keeps nothing begins at the front. */ }
  if (!kept) return;
  view.tab.set(kept.tab);
  effect(() => {
    const s = stage();
    if (!s || !kept?.eye) return;
    const { eye } = kept;
    kept = null;
    // A sheet that opens may turn the picture to what it is about; whoever comes back has seen that, and looked elsewhere.
    requestAnimationFrame(() => s.stands_at(eye));
  });
}

export function renew() {
  if (served) return;
  goes_on();
  const mine = blocks.draft?.peek();
  if (mine === undefined) return;
  let last = -Infinity, down = false;
  const hand = (is) => () => { (last = performance.now()), is !== undefined && (down = is); };
  for (const [name, is] of [["pointerdown", true], ["pointerup", false], ["pointercancel", false], ["pointermove"], ["wheel"], ["keydown"]]) addEventListener(name, hand(is), { capture: true, passive: true });
  const looks = () => {
    const sign = new Image();
    sign.onload = () => {
      renews.set(true);
      const now = performance.now(), ends = sign.naturalHeight === 2;
      if (sign.naturalWidth !== mine && !down && now - last > AWAY && (ends || now > STAYS)) {
        try { sessionStorage.setItem(KEY, JSON.stringify({ tab: view.tab.peek(), eye: stage.peek()?.eye ?? null })); } catch { /* As above. */ }
        return location.reload();
      }
      setTimeout(looks, LOOKS);
    };
    sign.onerror = () => setTimeout(looks, LOOKS);
    sign.src = `page-stand.svg?${Date.now()}`;
  };
  looks();
}
