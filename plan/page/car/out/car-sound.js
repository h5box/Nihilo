// What one hears. The buzzer has the pitches and the lengths that the car's program gives it, to the millisecond; the hum of the gears
// follows what the wheels do. How all of it sounds beyond that is made up here: a small magnetic sounder on a board, two cheap
// gear motors, keys that click, paper, a wooden desk.

"use strict";

/** Seconds between what the car does and what one hears: time enough to say it to the sound card beforehand. */
const AHEAD = 0.04;

class CarSound {
  constructor() {
    this.on = true;
    this.shift = null; // time of the sound card less that of the car, seconds
  }

  /** Browsers allow sound only after somebody has touched the page. */
  wake() {
    if (!this.air) {
      const Context = window.AudioContext || window.webkitAudioContext;
      if (!Context) return;
      this.woken = performance.now();
      const a = (this.air = new Context({ latencyHint: "interactive" }));
      this.out = a.createGain();
      this.out.gain.value = this.on ? 1 : 0;
      this.out.connect(a.createDynamicsCompressor()).connect(a.destination);
      // A small room answers for a fifth of a second.
      const room = a.createConvolver(), length = Math.round(a.sampleRate * 0.2), echo = a.createBuffer(2, length, a.sampleRate);
      for (let c = 0; c < 2; c++) { const d = echo.getChannelData(c); for (let i = 0; i < length; i++) d[i] = (Math.random() * 2 - 1) * Math.exp((-6 * i) / length) * 0.35; }
      room.buffer = echo;
      this.wet = a.createGain();
      this.wet.gain.value = 0.35;
      this.wet.connect(room).connect(this.out);
      const noise = (this.noise = a.createBuffer(1, a.sampleRate * 2, a.sampleRate)), d = noise.getChannelData(0);
      for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
      this.makeBuzzer();
      this.gears = [-0.35, 0.35].map((side, i) => this.makeGear(side, i));
    }
    if (this.air.state !== "running") this.air.resume().catch(() => {}); // on an iPhone a call leaves it "interrupted"
  }
  mute(on) { this.on = !on; if (this.air) this.out.gain.setTargetAtTime(on ? 0 : 1, this.air.currentTime, 0.015); }
  to(node, dry = 1, wet = 1) { const g = this.air.createGain(); g.gain.value = dry; node.connect(g).connect(this.out); if (wet) { const w = this.air.createGain(); w.gain.value = wet; node.connect(w).connect(this.wet); } }

  // ------------------------------------------------------------------ the car

  /** Pulses, half on and half off, and what a sounder tuned to 2.7 kHz makes of them. */
  makeBuzzer() {
    const a = this.air, count = 12, re = new Float32Array(count), im = new Float32Array(count), source = a.createOscillator(), body = a.createBiquadFilter(), low = a.createBiquadFilter(), gain = a.createGain();
    for (let k = 1; k < count; k += 2) im[k] = 2 / (k * Math.PI);
    source.setPeriodicWave(a.createPeriodicWave(re, im));
    body.type = "peaking"; body.frequency.value = 2700; body.Q.value = 2.2; body.gain.value = 7;
    low.type = "lowpass"; low.frequency.value = 7500;
    gain.gain.value = 0;
    source.connect(body).connect(low).connect(gain);
    this.to(gain, 1, 0.9);
    source.start();
    this.buzzer = { source, gain };
  }
  /** Notes of the car, [{ at: ms of its time, hertz }], and what time it is there now. */
  tones(list, now) {
    // The first key that is pressed also switches the sound on. That takes a moment, and its beep waits for it.
    if (!this.air || (this.air.state !== "running" && performance.now() - this.woken > 400)) return;
    const a = this.air, shift = a.currentTime - now / 1000 + AHEAD;
    // The two clocks may part a little. They are brought together only while nothing sounds.
    if (this.shift === null || Math.abs(shift - this.shift) > 0.12 || (!this.sounding && Math.abs(shift - this.shift) > 0.02)) this.shift = shift;
    for (const { at, hertz } of list) {
      const when = Math.max(at / 1000 + this.shift, a.currentTime), { source, gain } = this.buzzer;
      if (hertz) { source.frequency.setValueAtTime(hertz, when); gain.gain.setTargetAtTime(0.055, when, 0.0018); } else gain.gain.setTargetAtTime(0, when, 0.0035);
      this.sounding = hertz > 0;
    }
  }

  /** One gear motor: its brushes, its first pair of wheels, and the rattle of cheap plastic. */
  makeGear(side, i) {
    const a = this.air, gain = a.createGain(), low = a.createBiquadFilter(), pan = a.createStereoPanner ? a.createStereoPanner() : a.createGain(), voices = [], rough = a.createGain(), s = a.createBufferSource(), band = a.createBiquadFilter();
    gain.gain.value = 0;
    if (pan.pan) pan.pan.value = side;
    low.type = "lowpass"; low.frequency.value = 1700; low.Q.value = 0.6;
    for (const [part, loud, type] of [[1, 0.30, "sawtooth"], [4 / 3, 0.22, "sawtooth"], [4, 0.10, "triangle"]]) { const o = a.createOscillator(), g = a.createGain(); o.type = type; o.frequency.value = 40; g.gain.value = loud; o.connect(g).connect(low); o.start(); voices.push([o.frequency, part * (1 + i * 0.013)]); }
    // Teeth: noise that comes and goes with them.
    s.buffer = this.noise; s.loop = true; band.type = "bandpass"; band.frequency.value = 2300; band.Q.value = 0.7; rough.gain.value = 0.5;
    const teeth = a.createOscillator(), deep = a.createGain(); teeth.frequency.value = 20; deep.gain.value = 0.42; teeth.connect(deep).connect(rough.gain); teeth.start(); voices.push([teeth.frequency, 1 / 6]);
    s.connect(band).connect(rough).connect(gain); s.start();
    low.connect(gain); gain.connect(pan);
    this.to(pan, 1, 0.7);
    return { gain: gain.gain, tone: low.frequency, voices, speed: 0 };
  }
  /** How fast each wheel turns, radians in a second. 48 turns of the motor are one of the wheel; its brushes click six times in each. */
  whirr(speeds) {
    if (!this.air) return;
    const t = this.air.currentTime;
    speeds.forEach((speed, i) => {
      const g = this.gears[i], v = Math.abs(speed);
      if (Math.abs(v - g.speed) < 0.02 && !(v === 0 && g.speed)) return;
      g.speed = v;
      const hertz = Math.max(((v * 48) / (2 * Math.PI)) * 6, 12);
      for (const [f, part] of g.voices) f.setTargetAtTime(hertz * part, t, 0.02);
      g.tone.setTargetAtTime(700 + v * 190, t, 0.03);
      g.gain.setTargetAtTime(v < 0.05 ? 0 : 0.012 + 0.032 * Math.min(v / 5, 1.2), t, v < 0.05 ? 0.03 : 0.02);
    });
  }

  // ------------------------------------------------------------------ hands

  /** A short piece of noise through a filter, that dies away. */
  hiss(when, seconds, hertz, q, loud, wet = 0.5, type = "bandpass") {
    const a = this.air, s = a.createBufferSource(), f = a.createBiquadFilter(), g = a.createGain(), t = a.currentTime + when;
    s.buffer = this.noise; f.type = type; f.frequency.value = hertz; f.Q.value = q;
    g.gain.setValueAtTime(loud, t);
    g.gain.exponentialRampToValueAtTime(1e-4, t + seconds);
    s.connect(f).connect(g);
    this.to(g, 1, wet);
    s.start(t, Math.random());
    s.stop(t + seconds);
  }
  /** Something small and hard that rings for a moment. */
  knock(when, seconds, hertz, loud, wet = 0.5) {
    const a = this.air, o = a.createOscillator(), g = a.createGain(), t = a.currentTime + when;
    o.frequency.setValueAtTime(hertz * 1.25, t);
    o.frequency.exponentialRampToValueAtTime(hertz, t + seconds * 0.4);
    g.gain.setValueAtTime(loud, t);
    g.gain.exponentialRampToValueAtTime(1e-4, t + seconds);
    o.connect(g);
    this.to(g, 1, wet);
    o.start(t);
    o.stop(t + seconds);
  }
  key(down) {
    if (!this.air) return;
    this.hiss(0, 0.012, down ? 4300 : 5600, 0.8, down ? 1.3 : 0.7);
    this.knock(0.0005, 0.018, down ? 2600 : 3400, down ? 0.18 : 0.1);
    if (down) this.knock(0.001, 0.04, 420, 0.12);
  }
  /** Rubber and a foot of nylon come down on paper on wood. */
  put(hard = 1) { if (!this.air) return; this.knock(0, 0.1, 140, 0.55 * hard); this.knock(0.012, 0.05, 330, 0.2 * hard); this.hiss(0, 0.035, 800, 0.7, 0.36 * hard); }
  take() { if (!this.air) return; this.hiss(0, 0.05, 1200, 0.7, 0.07); }
  plug(goes) { if (!this.air) return; this.hiss(0, 0.09, 2600, 0.8, 0.12); this.knock(goes ? 0.08 : 0.02, 0.045, goes ? 700 : 950, 0.2); this.hiss(goes ? 0.08 : 0.02, 0.016, 3600, 1, 0.35); }
  peg() { if (!this.air) return; this.hiss(0, 0.02, 2100, 0.8, 0.8); this.knock(0, 0.05, 620, 0.22); this.knock(0.01, 0.04, 1150, 0.1); }
  paper() { if (!this.air) return; for (let i = 0; i < 4; i++) this.hiss(i * 0.035 + Math.random() * 0.02, 0.05, 3000 + Math.random() * 2500, 0.8, 0.045); }
}
