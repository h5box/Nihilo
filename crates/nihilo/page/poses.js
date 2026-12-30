// Joints that only stand somewhere: no force moves them, and nobody says that they would get there. It is also how anybody who knows the
// values of the joints alone finds out where the links are.

import { filmMath } from "./solids.js";

/** Where all links are: seven numbers for each. `values`: of the joints by the number of their link. `base`: of a link that is free, or a map of
 *  several by their numbers. */
export function posed(links, values, base) {
  const all = [], out = new Float32Array(7 * links.length);
  links.forEach((l, i) => {
    const [[kind, axis] = []] = typeof l.moves === "string" ? [[l.moves]] : Object.entries(l.moves), x = values.get(i) ?? 0;
    let pose = kind === "Free" ? (base instanceof Map ? base.get(i) : base) ?? l.stands : l.pose;
    if (kind === "About") pose = filmMath.then(pose, { at: [0, 0, 0], turn: [Math.cos(x / 2), ...axis.map((a) => a * Math.sin(x / 2))] });
    if (kind === "Along") pose = filmMath.then(pose, { at: axis.map((a) => a * x), turn: [1, 0, 0, 0] });
    if (l.parent != null) pose = filmMath.then(all[l.parent], pose);
    all.push(pose);
    out.set([...pose.at, ...pose.turn], 7 * i);
  });
  return out;
}

/** The source of a machine without a simulation: a joint goes where somebody puts it, evenly, for the eye to follow. */
export class PoseSource {
  constructor(hear, { scene, what }) { Object.assign(this, { hear, scene, what, at: new Map(), to: new Map(), seconds: 0 }); }
  async open() { this.row(); }
  async again() { this.row(); }
  do(m) {
    if (m.do === "begin") return this.at.clear(), this.to.clear(), this.row();
    if (m.do !== "joint") return;
    for (const [id, value] of Object.entries(m.goals)) this.to.set(id, value);
    if (!this.turning) (this.turning = true), (this.last = null), requestAnimationFrame((t) => this.turn(t));
  }
  turn(now) {
    const passed = Math.min(this.last == null ? 0.016 : (now - this.last) / 1000, 0.1), share = 1 - Math.exp(-passed / 0.06);
    (this.last = now), (this.seconds += passed);
    let there = true;
    for (const [id, to] of this.to) {
      const at = this.value(id), next = Math.abs(to - at) < 1e-4 ? to : at + (to - at) * share;
      this.at.set(id, next);
      if (next !== to) there = false;
    }
    this.row();
    if (there) (this.turning = false), this.to.clear();
    else requestAnimationFrame((t) => this.turn(t));
  }
  value(id) { return this.at.get(id) ?? this.what().things.find((x) => x.kind === "joint" && x.id === id)?.value ?? 0; }
  row() {
    const { things, tree } = this.what(), joints = things.filter((x) => x.kind === "joint"), curves = things.filter((x) => x.kind === "curve"), values = new Map(joints.map((j) => [tree.find((n) => n.id === j.of).at.link, this.value(j.id)]));
    this.hear({ is: "row", at: this.seconds, values: Float32Array.from(curves, (c) => this.value(c.of)), poses: posed(this.scene().links, values) });
  }
}
