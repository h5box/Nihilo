// How things of the description are called.

import { lang, wordOf, t } from "./kit/words.js";
import { called, controls, joints, quantity, sentence, titled } from "./store.js";

const HAN = /\p{Script=Han}/u;
const plainly = (name) => name.replace(/[_-]/g, " ").replace(/^./, (x) => x.toUpperCase());

/** Without that to which it belongs: `sw.pressed` of `sw`. */
const bare = (x) => (x.id.startsWith(`${x.of}.`) ? x.id.slice(x.of.length + 1) : x.id);
export function controlName(c) {
  const word = bare(c), name = wordOf("names", word) ?? (lang() === "en" ? plainly(word) : sentence(c.about) || plainly(word)), of = called(c.of ?? c.id);
  const alike = controls().filter((o) => bare(o) === word && !o.main === !c.main).length > 1;
  return (alike || c.kind === "button") && name !== of ? `${name}${HAN.test(of[0]) ? "·" : " "}${of}` : name;
}
/** Of whom it is, as the source calls it: `hub/V5` of `volts hub/V5`. */
const whose = (c) => c.id.slice(quantity(c).length + 1);
const ofJoint = (c) => joints().some((j) => j.id === c.of);
export const quantityName = (c) => t(quantity(c));
export const ownerName = (c) => (whose(c) === "supply" ? t("power") : ofJoint(c) ? titled(c.of) : quantity(c) === "volts" ? whose(c) : whose(c) === c.of ? titled(c.of) : `${titled(c.of)} ${whose(c).slice(c.of.length + 1)}`);
/** A net has its own name, which says that its volts are meant. */
export const curveName = (c) => (quantity(c) === "volts" && whose(c) !== "supply" && !ofJoint(c) ? whose(c) : `${ownerName(c)} ${quantityName(c)}`);
