#!/usr/bin/env node
// Writes out/car-shape.txt (bodies with their light, as text) and the raw tables of light for pictures.py.
//
//   pack.mjs WORK LIGHT OUT        LIGHT is the program made of light.c
//
// What nobody can see from outside is left out; corners that are the same are one.
import fs from 'node:fs';
import { execFileSync } from 'node:child_process';

const [work, light, out] = process.argv.slice(2), car = JSON.parse(fs.readFileSync(`${work}/car.json`));
execFileSync(light, ['cull', `${work}/triangles.bin`, `${work}/seen.bin`], { stdio: 'inherit' });
const seen = fs.readFileSync(`${work}/seen.bin`), known = new Map(), corners = [], index = [];
// What turns comes last: its corners have less light of their own.
const shown = car.tris.map((t, i) => [t, i]).filter(([, i]) => seen[i]).map(([t]) => t).sort((a, b) => (a[3] >= 7) - (b[3] >= 7) || a[3] - b[3]);
for (const [p, n, m, g] of shown) for (let k = 0; k < 3; k++) {
  const at = p.slice(3 * k, 3 * k + 3).map((v) => Math.round(v * 250)), dir = n.slice(3 * k, 3 * k + 3).map((v) => Math.round(v * 127)), key = [...at, ...dir, m, g].join();
  if (!known.has(key)) known.set(key, corners.push({ at, dir, m, g }) - 1);
  index.push(known.get(key));
}
if (corners.length > 65535) throw new Error(`${corners.length} corners are more than two bytes can count`);
fs.writeFileSync(`${work}/corners.bin`, Buffer.from(new Float32Array(corners.flatMap(({ at, dir, g }) => { const l = Math.hypot(...dir) || 1; return [...at.map((v) => v / 250), ...dir.map((v) => v / l), g]; })).buffer));
const from = Date.now();
execFileSync(light, ['bake', `${work}/triangles.bin`, `${work}/corners.bin`, `${work}/light.bin`], { stdio: 'inherit' });
console.log('light', ((Date.now() - from) / 1000).toFixed(1), 's');
const all = fs.readFileSync(`${work}/light.bin`), LAYERS = 18, still = corners.findIndex(({ g }) => g >= 7);
let at = corners.length * LAYERS;
const take = (n) => all.subarray(at, (at += n));
fs.writeFileSync(`${work}/board.raw`, take(200 * 240 * 17));
fs.writeFileSync(`${work}/floor.raw`, take(192 * 192 * 66));
const wheels = take(48 * 5 * 18 * 2);
// The file: four numbers (corners, those of them that do not turn, indices, bytes of the wheels' table), then the lists one after the other.
const head = Buffer.alloc(16), places = Buffer.alloc(corners.length * 6), dirs = Buffer.alloc(corners.length * 3), stuffs = Buffer.alloc(corners.length * 2), order = Buffer.alloc(index.length * 2);
[corners.length, still, index.length, wheels.length].forEach((v, i) => head.writeUInt32LE(v, 4 * i));
corners.forEach(({ at: p, dir, m, g }, i) => { p.forEach((v, k) => places.writeInt16LE(v, 6 * i + 2 * k)); dir.forEach((v, k) => dirs.writeInt8(v, 3 * i + k)); stuffs[2 * i] = m; stuffs[2 * i + 1] = g; });
index.forEach((v, i) => order.writeUInt16LE(v, 2 * i));
const own = Buffer.alloc((corners.length - still) * 2);
for (let i = still; i < corners.length; i++) all.copy(own, 2 * (i - still), i * LAYERS, i * LAYERS + 2);
const file = Buffer.concat([head, places, order, dirs, stuffs, all.subarray(0, still * LAYERS), own, wheels]);
fs.writeFileSync(`${out}/car-shape.txt`, file.toString('base64'));
console.log(corners.length, 'corners,', still, 'still,', index.length / 3, 'triangles,', file.length, 'bytes');
