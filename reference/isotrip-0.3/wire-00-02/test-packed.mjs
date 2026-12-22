// Run with node test-packed.mjs or import in a browser ES module.
import {unpack} from "./packed.mjs";

const u8 = (...a) => Uint8Array.of(...a);
const max = (1n << 64n) - 1n;
let checked = 0;
function same(out, expected) {
  if (!(out instanceof BigUint64Array) || out.length !== expected.length
      || out.some((x, i) => x !== expected[i])) {
    throw new Error("Unexpected unpack output in check " + (checked + 1));
  }
  ++checked;
}
function reject(code, ...args) {
  try { unpack(...args); }
  catch (error) {
    if (error.code !== code) throw error;
    ++checked;
    return;
  }
  throw new Error("Expected " + code);
}

same(unpack(0n, 64, 0, u8()), []);
same(unpack(max, 0, 3, u8()), [max, max, max]);
const first = unpack(12n, 3, 4, u8(0xd1, 1));
same(first, [13n, 14n, 19n, 12n]);
same(unpack(100n, 9, 2, u8(0xff, 3, 2)), [611n, 357n]);
same(unpack(0n, 64, 2, u8(1,0,0,0,0,0,0,128, 255,255,255,255,255,255,255,255)), [(1n<<63n)+1n, max]);
same(unpack(max - 7n, 3, 1, u8(7)), [max]);

reject("E_VECTOR", -1n, 1, 1, u8(0));
reject("E_VECTOR", max + 1n, 0, 1, u8());
reject("E_VECTOR", 0n, 65, 1, u8());
reject("E_VECTOR", 0n, -1, 1, u8());
reject("E_VECTOR", 0n, 2.5, 1, u8());
reject("E_VECTOR", 0n, 2, -1, u8());
reject("E_VECTOR", 0n, 3, 4, u8(0xd1, 0x11));
reject("E_VECTOR", max, 1, 3, u8(2));
reject("E_VECTOR", 1n, 64, 1, new Uint8Array(8).fill(255));
reject("E_EOF", 0n, 9, 1, u8(0));
reject("E_TRAILING", 0n, 0, 1, u8(0));
reject("E_LIMIT", 0n, 0, 2 ** 20 + 1, u8());

// Deterministic differential test. Interpret each payload as one unsigned
// little-endian BigInt, independent of the Wasm nine-byte extraction.
let state = 0x51c0ffee;
function next() {
  state ^= state << 13;
  state ^= state >>> 17;
  state ^= state << 5;
  return state >>> 0;
}
for (let width = 0; width <= 64; ++width) {
  const mask = (1n << BigInt(width)) - 1n;
  for (let k = 0; k < 16; ++k) {
    const n = 10 + next() % 60;
    const base = ((BigInt(next()) << 32n) | BigInt(next())) & (max - mask);
    const payload = Uint8Array.from({length: Math.ceil(n * width / 8)}, next);
    if (n * width % 8) payload[payload.length - 1] &= (1 << (n * width % 8)) - 1;
    const all = payload.reduceRight((value, byte) => value * 256n + BigInt(byte), 0n);
    const expected = Array.from({length: n}, (_, i) => base + ((all >> BigInt(i * width)) & mask));
    same(unpack(base, width, n, payload), expected);
  }
}

// Force memory growth, exercise the last possible read and verify ownership.
const limit = 2 ** 20;
const large = new Uint8Array(8 * limit);
large[large.length - 1] = 128;
const out = unpack(0n, 64, limit, large);
same(out.subarray(limit - 2), [0n, 1n << 63n]);
same(first, [13n, 14n, 19n, 12n]);
console.log("Packed vector Wasm probe passed " + checked + " checks, including 1040 seeded comparisons.");
