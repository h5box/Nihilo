#!/usr/bin/env node
// Lets a module for a page speak as a native simulator does: requests come from standard input, answers go back over it.
// The module lies beside this file and is called like it.
import { readFileSync } from "node:fs";
import { Socket } from "node:net";

const path = process.argv[1];
let said = "";
const text = (at, size) => new TextDecoder().decode(new Uint8Array(x.memory.buffer, at, size));
const cry = (at, size) => process.stderr.write(text(at, size));
const end = (code) => process.exit(code);
const { exports: x } = new WebAssembly.Instance(new WebAssembly.Module(readFileSync(path + ".wasm")), { page: { cry, end, clock: () => 0 } });
const wire = new Socket({ fd: 0, readable: true, writable: true });
const answer = (size) => wire.write(Buffer.from(new Uint8Array(x.memory.buffer, x.answer(), size).slice()));
x.begin();
// The greeting is as long as its own first four bytes say.
answer(4 + new DataView(x.memory.buffer).getUint32(x.answer(), true));
let have = Buffer.alloc(0);
wire.on("data", (more) => {
  have = Buffer.concat([have, more]);
  while (have.length >= 4 && have.length >= 4 + have.readUInt32LE(0)) {
    const size = 4 + have.readUInt32LE(0);
    new Uint8Array(x.memory.buffer).set(have.subarray(0, size), x.request());
    have = have.subarray(size);
    answer(x.turn());
  }
});
wire.on("end", () => process.exit(0));
