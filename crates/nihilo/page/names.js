// How things of the description are called.

import { lang, wordOf, t } from "./kit/words.js";
import { called, sentence, titled, what } from "./store.js";

const HAN = /\p{Script=Han}/u;
const plainly = (name) => name.replace(/[_-]/g, " ").replace(/^./, (x) => x.toUpperCase());

export function controlName(c) {
  const name = wordOf("names", c.name) ?? (lang() === "en" ? plainly(c.name) : sentence(c.brief) || plainly(c.name)), of = called(c.of);
  const alike = what().controls.filter((o) => o.name === c.name && o.main === c.main).length > 1;
  return (alike || c.kind === "button") && name !== of ? `${name}${HAN.test(of[0]) ? "·" : " "}${of}` : name;
}
const slides = (r) => what().joints.find((j) => j.id === r.joint)?.slides;
export const quantityName = (r) => t(slides(r) ? { angle: "place", torque: "force" }[r.quantity] ?? r.quantity : r.quantity);
/** Of whom it is. A net has its own name. */
export const ownerName = (r) => (r.id.startsWith("supply.") ? t("supply") : r.of || r.joint ? titled(r.name) + (r.element ? ` ${r.element}` : "") : r.name);
export const readingName = (r) => (r.of || r.joint || r.id.startsWith("supply.") ? `${ownerName(r)} ${quantityName(r)}` : r.name);
