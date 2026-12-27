
// The machine of joints that are a few numbers each as a run, see host.js.

class Own extends Engine {
  constructor(module, setup, tell) {
    super(module, setup, (m) => m.is === "done" && tell({ is: "done", scenario: m.plan }));
    this.page = tell;
    this.marks = "";
  }
  onward(seconds) {
    this.owed = (this.owed ?? 0) + seconds / this.setup.step;
    const steps = Math.floor(this.owed + 1e-6);
    if (steps > 0) (this.owed -= steps), this.run(steps);
  }
  row() {
    const all = new Float32Array(this.x.memory.buffer, this.x.row(), this.size), links = all.length - HEAD - JOINT * this.setup.joints.length;
    const beyond = this.setup.joints.map((_, i) => this.x.beyond(i)), first = all[4] < 0 ? null : { joint: all[4], by: all[5], since: all[6] };
    const marks = JSON.stringify([beyond, first?.joint, first?.by, all[3]]);
    if (marks !== this.marks) (this.marks = marks), this.page({ is: "marks", beyond, first, stopped: all[3] !== 0 });
    const values = new Float32Array(2 + JOINT * this.setup.joints.length);
    values.set(all.subarray(1, 3));
    values.set(all.subarray(HEAD + links), 2);
    return { values, poses: all.slice(HEAD, HEAD + links) };
  }
  begin(scenario) { (this.owed = 0), this.start(scenario ?? null); }
  does(m) {
    switch (m.do) {
      case "begin": return this.begin(m.scenario);
      case "joint": {
        this.plan = null;
        const goals = this.setup.joints.map(() => null);
        for (const [id, to] of Object.entries(m.goals)) goals[this.setup.joints.findIndex((j) => j.name === id)] = to;
        return super.go(goals);
      }
      case "stop": return (this.plan = null), this.x.stop(m.pressed);
      case "hold": return this.hold(m.held);
    }
  }
}
