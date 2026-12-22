// isotrip 0.2 • Packed vector probe. Import this ES module in a worker or Node.
// Pass only the payload after the base and width. The result owns its buffer.
// Limit for this probe: 2^20 entries, at most 257 scratch pages. There is one
// Wasm call per nonempty vector, no imports and no input-controlled code.
//
// These are the Wasm instructions, annotated in text format so this module
// needs no build step or separate .wasm fetch. The host bounds every access.
// Parameters: 0 base i64, 1 width i32, 2 count i32, 3 mask i64, 4 dst i32.
// Locals: 5 bit i32, 6 pos i32, 7 shift i64, 8 value i64. All start at 0.
const body = [
  0x02, 2, 0x7f, 2, 0x7e,       // (local i32 i32 i64 i64)
  0x03, 0x40,                   // loop
    0x20, 5, 0x41, 7, 0x71,     //   local.get 5  i32.const 7  i32.and
    0xad, 0x21, 7,              //   i64.extend_i32_u  local.set 7
    0x20, 5, 0x41, 3, 0x76,     //   local.get 5  i32.const 3  i32.shr_u
    0x22, 6, 0x29, 0, 0,        //   local.tee 6  i64.load align=1
    0x20, 7, 0x88,              //   local.get 7  i64.shr_u

    // A field can straddle nine bytes. Shift byte 9 in two steps so that
    // a byte-aligned field discards it (a single Wasm shift by 64 wraps).
    0x20, 6, 0x31, 0, 8,        //   local.get 6  i64.load8_u offset=8
    0x42, 56, 0x86,             //   i64.const 56  i64.shl
    0x42, 8, 0x20, 7, 0x7d,     //   i64.const 8  local.get 7  i64.sub
    0x86, 0x84,                 //   i64.shl  i64.or
    0x20, 3, 0x83,              //   local.get 3  i64.and
    0x20, 0, 0x7c,              //   local.get 0  i64.add
    0x22, 8, 0x20, 0, 0x54,     //   local.tee 8  local.get 0  i64.lt_u
    0x04, 0x40,                 //   if  ;; sum < base means u64 overflow
      0x41, 1, 0x0f,            //     i32.const 1  return
    0x0b,                       //   end
    0x20, 4, 0x20, 8, 0x37, 3, 0, // local.get 4  local.get 8  i64.store
    0x20, 5, 0x20, 1, 0x6a, 0x21, 5, // bit += width
    0x20, 4, 0x41, 8, 0x6a, 0x21, 4, // dst += 8
    0x20, 2, 0x41, 1, 0x6b, 0x22, 2, // count -= 1, leaving count on stack
    0x0d, 0,                    //   br_if 0
  0x0b,                         // end
  0x41, 0, 0x0b,                // i32.const 0  end
];

// All section and body lengths below fit in a single unsigned LEB128 byte.
function section(id, data) {
  if (data.length >= 128) throw new Error("Wasm section too large");
  return [id, data.length, ...data];
}
const moduleBytes = Uint8Array.of(
  0, 97, 115, 109, 1, 0, 0, 0,
  ...section(1, [1, 0x60, 5, 0x7e, 0x7f, 0x7f, 0x7e, 0x7f, 1, 0x7f]),
  ...section(3, [1, 0]),                  // one function of type 0
  ...section(5, [1, 1, 1, 0x81, 0x02]),   // memory 1..257 pages
  ...section(7, [2, 1, 109, 2, 0, 1, 102, 0, 0]), // exports m and f
  ...section(10, [1, body.length, ...body])
);
const {m: memory, f: decode} = new WebAssembly.Instance(new WebAssembly.Module(moduleBytes)).exports;
const littleEndian = new Uint8Array(Uint16Array.of(1).buffer)[0] === 1;

function fail(code, reason) {
  const error = new RangeError(code + " — " + reason);
  error.code = code;
  throw error;
}

/**
 * @param {bigint} base unsigned 64-bit base
 * @param {number} width bits per offset, 0..64
 * @param {number} count number of values to decode
 * @param {Uint8Array} packedBytes exact offset bytes, least significant bit first
 * @returns {BigUint64Array}
 */
export function unpack(base, width, count, packedBytes) {
  if (typeof base !== "bigint" || base < 0n || base >= 1n << 64n) fail("E_VECTOR", "base");
  if (!Number.isInteger(width) || width < 0 || width > 64) fail("E_VECTOR", "width");
  if (!Number.isSafeInteger(count) || count < 0) fail("E_VECTOR", "count");
  if (count > 2 ** 20) fail("E_LIMIT", "probe count limit");
  if (!(packedBytes instanceof Uint8Array)) throw new TypeError("Uint8Array required");

  const bits = count * width;
  const n = Math.ceil(bits / 8);
  if (packedBytes.length < n) fail("E_EOF", "short payload");
  if (packedBytes.length > n) fail("E_TRAILING", "extra bytes");
  if (!count) return new BigUint64Array(0);

  // The ninth byte read is always inside the input or its guard region,
  // including when width=0. Grow before creating views into Wasm memory.
  const dst = (n + 9 + 7) & ~7;
  const bytes = dst + 8 * count;
  if (bytes > memory.buffer.byteLength) memory.grow(Math.ceil((bytes - memory.buffer.byteLength) / 65536));
  const input = new Uint8Array(memory.buffer, 0, dst);
  input.set(packedBytes);
  input.fill(0, n);
  if (bits % 8 && input[n - 1] >>> (bits % 8)) fail("E_VECTOR", "nonzero padding");
  const mask = (1n << BigInt(width)) - 1n;
  if (decode(base, width, count, mask, dst)) fail("E_VECTOR", "base + offset exceeds u64");

  if (littleEndian) return new BigUint64Array(memory.buffer, dst, count).slice();
  const view = new DataView(memory.buffer, dst);
  const out = new BigUint64Array(count);
  for (let i = 0; i < count; ++i) out[i] = view.getBigUint64(i * 8, true);
  return out;
}
