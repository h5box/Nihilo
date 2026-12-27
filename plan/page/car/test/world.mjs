// node test/world.mjs: the car's own program in its small world does what a visitor of the page will ask of it. Takes two seconds.
import fs from 'node:fs'; import vm from 'node:vm'; import assert from 'node:assert/strict';
const out = new URL('../out/', import.meta.url);
const CarWorld = vm.runInThisContext(fs.readFileSync(new URL('car-world.js', out), 'utf8') + '\nCarWorld;');
const bytes = fs.readFileSync(new URL('car.wasm', out)), arrow = { F: 'up', B: 'down', L: 'left', R: 'right' }, deg = 180 / Math.PI;

class Player {
  static async at(seed, x = 0, y = 0, yaw = 0) {
    const p = new Player();
    p.car = await CarWorld.open(bytes, { seed });
    p.car.table(-0.45, -0.375, 0.45, 0.375);
    p.said = p.car.words();
    if (x || y || yaw) p.put(x, y, yaw);
    return p;
  }
  put(x, y, yaw) { this.car.lift(true); this.car.place(x, y, yaw); this.wait(0.3); this.car.lift(false); this.wait(0.3); }
  wait(s, until) { for (let i = 0; i < s * 60; i++) { this.car.run(1000 / 60); this.said.push(...this.car.words()); if (until?.()) return true; } return false; }
  tap(key) { if (key === 'go') this.from = this.said.length; this.car.key(key, true); this.wait(0.07); this.car.key(key, false); this.wait(0.1); }
  steps(program) { for (const c of program) this.tap(arrow[c]); this.tap('go'); }
  ends(s = 60) { return this.wait(s, () => this.said.length > this.from && /^(done|stop)/.test(this.said.at(-1))) ? (this.wait(0.5), this.said.at(-1)) : 'nothing'; }
}
const tests = {
  async 'a square comes back'() {
    for (let seed = 1; seed <= 12; seed++) {
      const p = await Player.at(seed);
      p.steps('FLFLFLFL');
      assert.equal(p.ends(), 'done 8', `car ${seed}`);
      const { x, y, yaw } = p.car.at;
      assert(Math.hypot(x, y) < 0.02 && Math.abs(yaw * deg - 360) < 5, `car ${seed}: ${x} ${y} ${yaw * deg}`);
    }
  },
  async 'it stops before every edge'() {
    for (const [yaw, room] of [[0, 0.45], [90, 0.375], [180, 0.45], [270, 0.375]]) {
      const p = await Player.at(3, 0, 0, yaw / deg);
      p.steps('FFFFFFFF');
      assert.match(p.ends(), /^stop \d: edge of the table$/);
      const left = room - Math.hypot(p.car.at.x, p.car.at.y);
      assert(left > 0.03 && left < 0.06, `${yaw}: ${left}`);
      assert.equal(p.car.at.lamps.bad, 1);
    }
    const p = await Player.at(4);
    p.steps('BBBBBBBB');
    assert.match(p.ends(), /edge of the table/);
  },
  async 'picked up, it stops, and goes on nowhere'() {
    const p = await Player.at(5);
    p.steps('FFFF'); p.wait(1.5);
    assert(p.car.at.x > 0.02);
    p.car.lift(true);
    const s = p.car.now;
    assert.match(p.ends(2), /^stop \d: not on the table$/);
    assert(p.car.now - s < 700);
    p.tap('go');
    assert.equal(p.ends(3), 'stop 0: not on the table');
    p.car.place(0.1, -0.25, Math.PI / 2); p.wait(0.3); p.car.lift(false); p.wait(0.4);
    p.tap('go');
    assert.equal(p.ends(), 'done 4', 'the steps are still there');
    assert(Math.abs(p.car.at.x - 0.1) < 0.02 && Math.abs(p.car.at.y - 0.15) < 0.02, `${p.car.at.x} ${p.car.at.y}`);
  },
  async 'a held wheel ends it'() {
    for (const side of ['left', 'right']) {
      const p = await Player.at(6);
      p.steps('FF'); p.wait(1.2);
      p.car.hold(side, true);
      assert.match(p.ends(3), /a wheel is held|lost count|discs and gyro/);
      p.car.hold(side, false); p.tap('clear'); p.steps('F');
      assert.equal(p.ends(), 'done 1');
      p.car.hold(side, true); p.tap('go');
      assert.equal(p.ends(3), 'stop 0: a wheel is held');
    }
  },
  async 'at the charger it does not walk'() {
    const p = await Player.at(7);
    p.car.charger(true); p.wait(0.2);
    assert.equal(p.car.at.lamps.charging, 1);
    p.steps('F');
    assert.equal(p.ends(3), 'stop 0: charger');
    p.car.charger(false); p.wait(0.3); p.tap('go');
    assert.equal(p.ends(), 'done 1');
  },
  async 'off and on again'() {
    const p = await Player.at(8, 0.1, 0.05, 1);
    p.car.key('clear', true); p.wait(2.6); p.car.key('clear', false); p.wait(0.5);
    assert.equal(p.said.at(-1), 'off');
    assert.equal(p.car.at.awake, false);
    p.tap('up'); p.wait(0.5);
    assert.equal(p.said.at(-1), 'off', 'an arrow does not wake it');
    p.car.lift(true); p.car.place(-0.1, 0, 0); p.wait(0.5); p.car.lift(false);
    p.tap('go'); p.wait(0.6);
    assert.equal(p.said.at(-1), 'ready');
    assert(p.car.at.awake && Math.abs(p.car.at.x + 0.1) < 1e-3);
    p.steps('F');
    assert.equal(p.ends(), 'done 1');
    p.wait(302);
    assert.equal(p.said.at(-1), 'off', 'after five minutes it switches itself off');
    await new Promise(setImmediate); // the next life of the program is made between two pictures
    p.car.charger(true); p.wait(0.6);
    assert.equal(p.said.at(-1), 'ready', 'the charger wakes it as well');
  },
  async 'keys: 64 steps, clear, lamps and sound'() {
    const p = await Player.at(9);
    p.car.tones();
    p.car.key('left', true); p.wait(0.05);
    assert.equal(p.car.at.lamps.left, 1);
    p.car.key('left', false); p.wait(0.4);
    assert.equal(p.car.at.lamps.left, 0);
    assert.deepEqual(p.car.tones().map((t) => t.hertz), [2349, 0]);
    for (let i = 0; i < 64; i++) p.tap('up');
    assert.equal(p.said.filter((l) => /^\+/.test(l)).length, 64);
    assert.equal(p.said.at(-1), 'full');
    p.tap('clear');
    assert.equal(p.said.at(-1), 'cleared');
    p.tap('go'); p.wait(0.3);
    assert.equal(p.said.at(-1), 'no steps');
    p.car.key('right', true); p.car.key('right', false); p.wait(0.3);
    assert.equal(p.said.at(-1), '+R 1', 'the shortest tap counts');
  },
};
let bad = 0;
for (const [name, test] of Object.entries(tests)) {
  const from = performance.now();
  try { await test(); console.log(`ok   ${name} (${Math.round(performance.now() - from)} ms)`); } catch (e) { bad++; console.log(`FAIL ${name}: ${e.message}`); }
}
process.exit(bad ? 1 : 0);
