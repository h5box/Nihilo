// The car itself: its own program, compiled as it is, and a small calculation of its motors, wheels, sensors and table (src/world/world.c). The page gives it
// time and hands, and reads where it stands, what its lamps show, what it says and what it plays.

"use strict";

const KEYS = ["up", "down", "left", "right", "go", "clear"], LAMPS = ["up", "down", "left", "right", "bad", "charging", "full"];

class CarWorld {
  /** A car that has been switched on and has said that it is ready. */
  static async open(bytes, { seed = 1 } = {}) {
    const world = new CarWorld();
    world.module = await WebAssembly.compile(bytes);
    world.spare = await world.life();
    world.wake();
    world.car.car_build(seed);
    world.key("go", true);
    world.run(60);
    world.key("go", false);
    world.run(400);
    world.tones();
    return world;
  }

  /** One life of the program, from its first line until the car is switched off. Its memory is its own. */
  async life() {
    const life = { exports: null };
    const pause = () => {
      const e = life.exports, folded = e.car_folded();
      if (e.asyncify_get_state() === 2) return e.asyncify_stop_rewind(); // it is back where it paused, and goes on
      new Uint32Array(e.memory.buffer, folded, 2).set([folded + 8, folded + e.car_folded_n()]);
      e.asyncify_start_unwind(folded);
    };
    life.exports = (await WebAssembly.instantiate(this.module, { env: { pause } })).exports;
    life.exports._initialize?.();
    return life.exports;
  }

  /** The supply comes: the program begins anew, everything around it stays as it was. */
  wake() {
    const before = this.car, next = this.spare;
    this.wanted = !next; // the next life is being made: it begins as soon as it is there
    if (!next) return;
    if (before) new Uint8Array(next.memory.buffer, next.car_keeps(), next.car_keeps_n()).set(new Uint8Array(before.memory.buffer, before.car_keeps(), before.car_keeps_n()));
    this.car = next;
    this.began = this.dead = false;
    this.spare = null;
    this.life().then((life) => { this.spare = life; if (this.wanted) this.wake(); });
  }

  constructor() {
    this.at = { x: 0, y: 0, yaw: 0, wheel: [0, 0], speed: 0, turning: 0, amps: [0, 0], lamps: {}, awake: false, lifted: false, hangs: false };
    this.now = this.owed = 0;
    this.heard = "";
    this.lines = [];
    this.played = [];
  }

  run(ms) {
    this.owed += ms;
    const whole = Math.floor(this.owed), car = this.car;
    if (whole < 1) return;
    this.owed -= whole;
    if (this.dead) car.car_rests(whole);
    else {
      car.car_give(whole);
      if (this.began) car.asyncify_start_rewind(car.car_folded());
      this.began = true;
      car.car_go();
      if (car.asyncify_get_state() === 1) car.asyncify_stop_unwind();
    }
    this.read();
  }

  read() {
    const { car, at } = this, from = car.car_at(), v = new Float64Array(car.memory.buffer, from, 24);
    [at.x, at.y, at.yaw, at.wheel[0], at.wheel[1], at.speed, at.turning, at.amps[0], at.amps[1]] = v;
    LAMPS.forEach((name, i) => (at.lamps[name] = v[9 + i]));
    at.awake = v[16] > 0;
    at.lifted = v[17] > 0;
    at.hangs = v[18] > 0;
    this.now = v[19];
    this.dead = v[20] > 0;
    const n = car.car_said_n(), text = new Uint8Array(car.memory.buffer, car.car_said(), n);
    for (const c of text) c === 10 ? (this.lines.push(this.heard), (this.heard = "")) : (this.heard += String.fromCharCode(c));
    const notes = car.car_tones_n(), list = new Float64Array(car.memory.buffer, car.car_tones(), 2 * notes);
    for (let i = 0; i < notes; i++) this.played.push({ at: list[2 * i], hertz: list[2 * i + 1] });
    if (this.dead && this.played.length && this.played.at(-1).hertz) this.played.push({ at: this.now, hertz: 0 });
  }

  key(name, down) {
    this.car.car_key(KEYS.indexOf(name), down ? 1 : 0);
    if (name === "go" && down && this.dead) this.wake();
  }
  lift(on) { this.car.car_lift(on ? 1 : 0); }
  place(x, y, yaw) { this.car.car_place(x, y, yaw); }
  hold(side, on) { this.car.car_hold(side === "right" ? 1 : 0, on ? 1 : 0); }
  charger(on) {
    this.car.car_charger(on ? 1 : 0);
    if (on && this.dead) this.wake(); // the charger feeds the program as well
  }
  table(x0, y0, x1, y1) { this.car.car_table(x0, y0, x1, y1); }

  words() { return this.lines.splice(0); }
  tones() { return this.played.splice(0); }
}
