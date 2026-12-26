// What one hears. The buzzer has the frequency that the firmware gives it, and begins and ends when it does. How it and
// everything else sound beyond that is made up here: a small magnetic sounder in a plastic case, a key, a plug, a fan.

"use strict";

class Sound {
  constructor() {
    this.on = true;
    this.hertz = 0;
  }

  /** Browsers allow sound only after somebody has touched the page. */
  wake() {
    if (!this.air) {
      const Context = window.AudioContext || window.webkitAudioContext;
      if (!Context) return;
      const a = (this.air = new Context({ latencyHint: "interactive" }));
      this.out = a.createGain();
      this.out.gain.value = this.on ? 1 : 0;
      const limit = a.createDynamicsCompressor();
      this.out.connect(limit).connect(a.destination);
      // A small room answers for a fifth of a second.
      const room = a.createConvolver(), length = Math.round(a.sampleRate * 0.22), echo = a.createBuffer(2, length, a.sampleRate);
      for (let c = 0; c < 2; c++) { const d = echo.getChannelData(c); for (let i = 0; i < length; i++) d[i] = (Math.random() * 2 - 1) * Math.exp((-6 * i) / length) * 0.35; }
      room.buffer = echo;
      this.wet = a.createGain();
      this.wet.gain.value = 0.35;
      this.wet.connect(room).connect(this.out);
      const noise = (this.noise = a.createBuffer(1, a.sampleRate * 2, a.sampleRate)), d = noise.getChannelData(0);
      for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
      if (this.hertz) this.tone(this.hertz, this.duty);
    }
    if (this.air.state === "suspended") this.air.resume();
  }

  mute(on) {
    this.on = !on;
    if (this.air) this.out.gain.setTargetAtTime(on ? 0 : 1, this.air.currentTime, 0.015);
  }

  to(node, dry = 1, wet = 1) {
    const g = this.air.createGain();
    g.gain.value = dry;
    node.connect(g).connect(this.out);
    if (wet) { const w = this.air.createGain(); w.gain.value = wet; node.connect(w).connect(this.wet); }
  }

  /** The buzzer: pulses of this frequency, and what a sounder tuned to 2.7 kHz makes of them. */
  tone(hertz, duty = 0.5) {
    [this.hertz, this.duty] = [hertz, duty];
    if (!this.air) return;
    const now = this.air.currentTime;
    if (!hertz) {
      if (this.buzz) { this.buzz.gain.gain.cancelScheduledValues(now); this.buzz.gain.gain.setTargetAtTime(0, now, 0.004); this.buzz.source.stop(now + 0.06); this.buzz = null; }
      return;
    }
    if (this.buzz) { this.buzz.source.frequency.setValueAtTime(hertz, now); return; }
    const a = this.air, count = 12, re = new Float32Array(count), im = new Float32Array(count);
    for (let k = 1; k < count; k++) (re[k] = Math.sin(2 * Math.PI * k * duty) / (k * Math.PI)), (im[k] = (1 - Math.cos(2 * Math.PI * k * duty)) / (k * Math.PI));
    const source = a.createOscillator(), body = a.createBiquadFilter(), gain = a.createGain();
    source.setPeriodicWave(a.createPeriodicWave(re, im));
    source.frequency.value = hertz;
    Object.assign(body, { type: "peaking" });
    body.frequency.value = 2700;
    body.Q.value = 3;
    body.gain.value = 9;
    gain.gain.setValueAtTime(0, now);
    gain.gain.setTargetAtTime(0.06, now, 0.0025);
    source.connect(body).connect(gain);
    this.to(gain, 1, 0.9);
    source.start(now);
    this.buzz = { source, gain };
  }

  /** A short piece of noise through a filter, that dies away. */
  hiss(when, seconds, hertz, q, loud, wet = 0.5, type = "bandpass") {
    const a = this.air, s = a.createBufferSource(), f = a.createBiquadFilter(), g = a.createGain(), t = a.currentTime + when;
    s.buffer = this.noise;
    f.type = type;
    f.frequency.value = hertz;
    f.Q.value = q;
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
    // The spring snaps, the cap rings, the case answers.
    this.hiss(0, 0.014, down ? 3900 : 5200, 0.8, down ? 2.6 : 1.5);
    this.knock(0.0005, 0.02, down ? 2300 : 3100, down ? 0.34 : 0.2);
    this.knock(0.001, 0.034, down ? 980 : 1350, down ? 0.3 : 0.14);
    if (down) this.knock(0.002, 0.06, 210, 0.26);
  }
  plug(goes) {
    if (!this.air) return;
    this.hiss(goes ? 0.14 : 0, 0.09, 2600, 0.8, 0.12);
    this.knock(goes ? 0.22 : 0.02, 0.045, goes ? 700 : 950, 0.22);
    this.hiss(goes ? 0.22 : 0.02, 0.016, 3600, 1, 0.4);
  }
  rocker() {
    if (!this.air) return;
    this.hiss(0, 0.022, 2100, 0.8, 1.8);
    this.knock(0, 0.07, 400, 0.5);
    this.knock(0.012, 0.04, 900, 0.25);
  }
  put() {
    if (!this.air) return;
    this.knock(0.12, 0.09, 170, 0.35);
    this.hiss(0.12, 0.03, 900, 0.7, 0.25);
  }
  breath() {
    if (!this.air) return;
    const a = this.air, s = a.createBufferSource(), f = a.createBiquadFilter(), g = a.createGain(), t = a.currentTime;
    s.buffer = this.noise;
    f.type = "bandpass";
    f.Q.value = 0.7;
    f.frequency.setValueAtTime(700, t);
    f.frequency.linearRampToValueAtTime(480, t + 1);
    g.gain.setValueAtTime(0, t);
    g.gain.linearRampToValueAtTime(0.16, t + 0.18);
    g.gain.linearRampToValueAtTime(0, t + 1.05);
    s.connect(f).connect(g);
    this.to(g, 1, 0.4);
    s.start(t);
    s.stop(t + 1.1);
  }
  /** A hair dryer as long as it is held. */
  dryer(on) {
    if (!this.air) return;
    const a = this.air, t = a.currentTime;
    if (!on) {
      if (this.fan) { const { gain, all, pitch } = this.fan; gain.gain.cancelScheduledValues(t); gain.gain.setTargetAtTime(0, t, 0.14); pitch.forEach((p) => p.setTargetAtTime(60, t, 0.3)); all.forEach((n) => n.stop(t + 1)); this.fan = null; }
      return;
    }
    if (this.fan) return;
    const gain = a.createGain(), s = a.createBufferSource(), low = a.createBiquadFilter(), hum = a.createGain(), pitch = [], all = [s];
    s.buffer = this.noise;
    s.loop = true;
    low.type = "lowpass";
    low.frequency.value = 1500;
    hum.gain.value = 0.05;
    for (const hertz of [212, 424, 640]) { const o = a.createOscillator(); o.type = "sawtooth"; o.frequency.setValueAtTime(hertz * 0.4, t); o.frequency.setTargetAtTime(hertz, t, 0.16); o.connect(hum); o.start(t); all.push(o); pitch.push(o.frequency); }
    s.connect(low).connect(gain);
    hum.connect(low);
    gain.gain.setValueAtTime(0, t);
    gain.gain.setTargetAtTime(0.16, t, 0.12);
    this.to(gain, 1, 0.5);
    s.start(t);
    this.fan = { gain, all, pitch };
  }
}
