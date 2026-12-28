// Packed lists: base64 around the number of bytes and an LZ4 block

export function unpack(text) {
  const packed = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
  const from = new Numbers(packed);
  const out = new Uint8Array(from.next());
  let [i, o] = [from.at, 0];
  const length = (n) => {
    if (n < 15) return n;
    let more;
    do n += more = packed[i++];
    while (more === 255);
    return n;
  };
  while (i < packed.length) {
    const token = packed[i++];
    const literals = length(token >> 4);
    out.set(packed.subarray(i, i + literals), o);
    i += literals;
    o += literals;
    if (i >= packed.length) break;
    let back = o - (packed[i] | (packed[i + 1] << 8));
    i += 2;
    // Byte by byte: what is repeated may reach into what is being written.
    for (const end = o + 4 + length(token & 15); o < end; ) out[o++] = out[back++];
  }
  return out;
}

/** Whole numbers of variable length, seven bits a byte. */
export class Numbers {
  constructor(bytes) {
    this.bytes = bytes;
    this.at = 0;
  }
  next() {
    let [value, scale] = [0, 1];
    for (;;) {
      const byte = this.bytes[this.at++];
      value += (byte & 127) * scale;
      if (byte < 128) return value;
      scale *= 128;
    }
  }
  signed() {
    const v = this.next();
    return v % 2 ? -(v + 1) / 2 : v / 2;
  }
}

/** The result of `make(key)`, worked out when it is first asked for. */
export function once(make) {
  const known = new Map();
  return (key) => {
    if (!known.has(key)) known.set(key, make(key));
    return known.get(key);
  };
}
