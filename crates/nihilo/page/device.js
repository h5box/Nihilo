
// The simulated device as a run, see host.js.

/** Seconds of the device between two values of something that moves slowly from one to another. */
const GLIDE = 0.05;

class Own extends Simulator {
  constructor(module, setup, tell) {
    super(module, setup, (m) => this.pass(m));
    Object.assign(this, { page: tell, plan: null, glides: [] });
    this.knobs = new Map(setup.knobs.map((k) => [k.id, k]));
  }
  /** What the simulator says by its numbers the page hears by names. */
  pass(m) {
    const { setup, page } = this;
    if (!page) return;
    if (m.is === "lamp") page({ is: "show", id: setup.lamps[m.lamp].id, amps: m.amps });
    else if (m.is === "tone") page({ is: "show", id: setup.sounders[m.sounder].id, hertz: m.hertz, duty: m.duty });
    else if (m.is === "picture") {
      const screen = setup.screens.find((s) => s.part === m.part), lamp = setup.lamps.find((l) => l.part === m.part);
      page({ ...m, is: "show", id: (screen ?? lamp).id });
    } else if (m.is === "line") page({ is: "line", id: setup.parts[m.part][0], line: m.line });
    else if (m.is === "fault") page({ is: "fault", at: m.at, who: setup.parts[m.part][0], text: m.text });
    else if (m.is === "left") page({ ...m, net: setup.tried?.find((n) => n.net === m.net)?.name });
  }
  onward(seconds) {
    const until = this.now() + seconds;
    while (this.now() < until - 1e-9) {
      let next = Math.min(this.now() + STRIDE, until);
      const { plan } = this;
      if (plan?.steps.length) next = Math.min(next, Math.max(plan.steps[0].at, this.now()));
      if (next > this.now()) this.run(next);
      while (plan?.steps.length && plan.steps[0].at <= this.now() + 1e-9) this.act_(plan.steps.shift());
      this.glide();
      if (plan && this.now() >= plan.seconds - 1e-9) (this.plan = null), this.page({ is: "done", scenario: plan.name });
    }
    this.look();
  }
  /** A step of a scenario; the page hears what it changes. */
  act_(deed) {
    this.deed(deed.act);
    if (deed.air != null) this.page({ is: "air", value: deed.air });
    if (!deed.knob) return;
    const [number, value, over] = deed.knob, knob = this.setup.knobs.find((k) => k.number === number);
    if (!knob) return;
    const was = this.values.get(knob.id);
    if (deed.press) this.shows(knob.id, value), this.glides.push({ id: knob.id, at: this.now() + over, to: was });
    else if (over > GLIDE) for (let t = GLIDE; t < over + GLIDE; t += GLIDE) this.glides.push({ id: knob.id, at: this.now() + Math.min(t, over), to: was + (value - was) * Math.min(t / over, 1) });
    else this.shows(knob.id, value);
  }
  glide() {
    if (!this.glides.length) return;
    const now = this.now() + 1e-9;
    for (const g of this.glides.filter((g) => g.at <= now)) this.shows(g.id, g.to);
    this.glides = this.glides.filter((g) => g.at > now);
  }
  shows(id, value) { this.values.set(id, value), this.page({ is: "set", id, value }); }
  row() {
    const { x, setup } = this, values = new Float32Array(setup.meters.length);
    setup.meters.forEach((m, i) => (values[i] = m.net != null ? x.volts(m.net) : (m.minus ? -1 : 1) * x.amps(m.param)));
    return { values, poses: null };
  }
  begin(scenario) {
    const story = scenario == null ? null : this.setup.stories.find((s) => s.name === scenario);
    this.wake(story?.ambient ?? 25);
    this.glides = [];
    this.values = new Map(this.setup.knobs.map((k) => [k.id, k.now]));
    for (const l of this.setup.lamps) this.page({ is: "show", id: l.id, amps: 0 });
    this.plan = story && { ...story, steps: story.steps.slice() };
  }
  /** Parts that take more than a tenth of the time, the first one the most. The circuit is none: `by` is what switches it. */
  asked(on) {
    const name = (part) => this.setup.parts[part][0];
    this.x.clocked(on);
    if (!on) return this.most().filter((m) => m.share > 0.1).map(({ part, driver }) => (part < 0 ? { by: driver === undefined ? null : name(driver) } : { id: name(part) }));
  }
  does(m) {
    switch (m.do) {
      case "begin": return this.begin(m.scenario);
      case "set": this.values.set(m.id, m.value); return this.set(this.knobs.get(m.id).number, m.value);
      case "say": return this.say(this.setup.parts.findIndex((p) => p[0] === m.id), m.text);
    }
  }
}
