// A small server for out/, and a browser with a graphics card made of software.
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path'; import { createRequire } from 'node:module'; import { execSync } from 'node:child_process';
const require = createRequire(execSync('npm root -g').toString().trim() + '/');
export const { chromium } = require('playwright');
const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..', 'out');
const KINDS = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.wasm': 'application/wasm', '.webp': 'image/webp', '.txt': 'text/plain' };
export const serve = (from = root) => new Promise((done) => { const s = http.createServer((q, r) => { const f = path.join(from, path.normalize(new URL(q.url, 'http://x').pathname)); fs.readFile(f, (e, d) => { r.writeHead(e ? 404 : 200, { 'content-type': KINDS[path.extname(f)] ?? 'application/octet-stream' }); r.end(d); }); }).listen(0, () => done({ url: `http://localhost:${s.address().port}/`, close: () => s.close() })); });
export const browse = () => chromium.launch({ args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--autoplay-policy=no-user-gesture-required'] });
