// How things of the description are called.

import { lang, wordOf, t } from "./kit/words.js";
import { called, controls, curves, joints, quantity, sentence } from "./store.js";

const HAN = /\p{Script=Han}/u;
/** A word that no table has, such as that of a knob in a package. Never for a name of the source, which one has to find there again. */
export const spelled = (name) => name.replace(/[_-]/g, " ").replace(/^./, (x) => x.toUpperCase());

/** Without that to which it belongs: `sw.pressed` of `sw`. */
const bare = (x) => (x.id.startsWith(`${x.of}.`) ? x.id.slice(x.of.length + 1) : x.id);
export function controlName(c) {
  const word = bare(c), own = word === c.id ? called(word) : spelled(word), name = wordOf("names", word) ?? (lang() === "en" ? own : sentence(c.about) || own), of = called(c.of ?? c.id);
  // In English a button is called by what is pressed, without a verb before it.
  if (c.kind === "button" && word === "pressed" && !HAN.test(of) && lang() === "en") return /button|key/i.test(of) ? called(of) : `${called(of)} button`;
  const alike = controls().filter((o) => bare(o) === word && !o.main === !c.main).length > 1;
  return (alike || c.kind === "button") && name !== of ? `${name}${HAN.test(of[0]) ? "·" : " "}${of}` : name;
}
/** Of whom it is, as the source calls it: `hub/V5` of `volts hub/V5`. */
const whose = (c) => c.id.slice(quantity(c).length + 1);
const ofJoint = (c) => joints().some((j) => j.id === c.of);
export const quantityName = (c) => t(quantity(c));
/** Which of several of one part: the name that its package has for a piece of its model. */
const element = (c) => { const name = whose(c).slice(c.of.length + 1); return wordOf("names", name) ?? called(name); };
const alone = (c) => whose(c) === c.of || curves().filter((o) => o.of === c.of && quantity(o) === quantity(c)).length === 1;
export const ownerName = (c) => (whose(c) === "supply" ? t("power") : ofJoint(c) ? called(c.of) : quantity(c) === "volts" ? whose(c) : alone(c) ? called(c.of) : `${called(c.of)} ${element(c)}`);
/** A net has its own name, which says that its volts are meant. */
export const curveName = (c) => (quantity(c) === "volts" && whose(c) !== "supply" && !ofJoint(c) ? whose(c) : `${ownerName(c)} ${quantityName(c)}`);
