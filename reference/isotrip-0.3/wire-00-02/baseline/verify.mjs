// isotrip 0.1 fixture reader, Node 24+. Run "node verify.mjs" beside manifest.json.
// Local vectors only. Checks wire and explicit RDF data. Treats asset sources as
// opaque bytes, does not validate adapter syntax or generate their virtual graphs.
// IRI and language syntax checks are deliberately partial. No network or plugins.
import { strict as assert } from 'node:assert'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { zstdDecompressSync } from 'node:zlib'

const MAX = (1n << 64n) - 1n
const RDF = 'http://www.w3.org/1999/02/22-rdf-syntax-ns#'
const XSD = 'http://www.w3.org/2001/XMLSchema#'
// Fixture limits only. The decoder materializes an entire value for comparison.
const BYTES = 16 * 1024 * 1024, ITEMS = 1 << 18
const utf8 = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })
function fail(code) { throw Object.assign(new Error(code), { code }) }
function check(value, code) { if (!value) fail(code) }
function limit(n, ceiling = ITEMS) { check(n <= ceiling, 'E_LIMIT'); return Number(n) }
function text(bytes) { try { return utf8.decode(bytes) } catch { fail('E_UTF8') } }
function sha(...parts) {
  const hash = createHash('sha256')
  for (const part of parts) hash.update(part)
  return hash.digest()
}

class Cursor {
  constructor(buf) { this.buf = buf; this.pos = 0 }
  get left() { return this.buf.length - this.pos }
  take(n, error = 'E_EOF') {
    check(n <= this.left, error)
    const start = this.pos
    this.pos += Number(n)
    return this.buf.subarray(start, this.pos)
  }
  byte() { return this.take(1)[0] }
  u() {
    let x = 0n
    for (let i = 0; i < 10; ++i) {
      const b = this.byte()
      check(i < 9 || b <= 1, 'E_VARINT')
      x |= BigInt(b & 127) << BigInt(7 * i)
      if (b < 128) { check(!i || b !== 0, 'E_VARINT'); return x }
    }
    fail('E_VARINT')
  }
  bytes() { return this.take(this.u()) }
  string() { return text(this.bytes()) }
  done(code = 'E_TRAILING') { check(!this.left, code) }
}

// Check framing separately because a Zstandard decoder may accept concatenation.
// Frame header and block fields follow RFC 8878 sections 3.1.1.1 and 3.1.1.2.
function decompress(bytes, size, dictionary) {
  try {
    const c = new Cursor(bytes)
    check(c.take(4).readUInt32LE() === 0xfd2fb528, 'E_CODEC')
    const d = c.byte(), single = d & 32
    check(!(d & 0x1b) && (single || d >> 6), 'E_CODEC')
    if (!single) {
      const w = c.byte()
      limit(2 ** (10 + (w >> 3)) * (1 + (w & 7) / 8), BYTES)
    }
    const n = 1 << (d >> 6), field = c.take(n)
    const fcs = n === 8 ? field.readBigUInt64LE() : BigInt(field.readUIntLE(0,n) + (n === 2 ? 256 : 0))
    check(fcs === size, 'E_LENGTH')
    let block
    do {
      block = c.take(3).readUIntLE(0,3)
      const type = (block >> 1) & 3
      check(type !== 3, 'E_CODEC')
      c.take(type === 1 ? 1 : block >> 3)
    } while (!(block & 1))
    if (d & 4) c.take(4)
    c.done('E_CODEC')
    return zstdDecompressSync(bytes, { maxOutputLength: Math.max(1,Number(size)), dictionary })
  } catch (e) {
    if (e.code === 'E_LIMIT' || e.code === 'E_LENGTH') throw e
    fail('E_CODEC')
  }
}

function record(c) {
  const pos = c.pos, kind = c.byte(), key = c.u(), codec = c.byte()
  const size = c.u(), stored = c.bytes()
  return { kind, key, codec, size, stored, wire: c.buf.subarray(pos,c.pos) }
}
function body(r, budget, zdict) {
  check(r.codec <= 2, 'E_CODEC')
  if ([0x0f,0x20,0x7f].includes(r.kind)) check(!r.codec, 'E_CODEC')
  if (r.codec === 2) check(zdict?.length, 'E_PRIOR')
  budget.raw -= limit(r.size, BYTES)
  check(budget.raw >= 0, 'E_LIMIT')
  const raw = r.codec ? decompress(r.stored,r.size,r.codec === 2 ? zdict : undefined) : r.stored
  check(BigInt(raw.length) === r.size, 'E_LENGTH')
  return new Cursor(raw)
}

function* archive(header, c) {
  check(c.left >= 45, 'E_EOF')
  const tail = c.buf.subarray(-44), len = tail.subarray(0,8), end = tail.subarray(40)
  check(end.equals(Buffer.from('IEND')), 'E_INDEX')
  const l = len.readBigUInt64LE()
  check(l <= c.left - 44, 'E_INDEX')
  const records = new Cursor(c.take(c.left - 44 - Number(l)))
  const d = new Cursor(c.take(l))
  check(sha(header,d.buf,len,end).equals(tail.subarray(8,40)), 'E_ROOT')
  const count = limit(d.u())
  for (let i = 0; i < count; ++i) {
    const kind = d.byte(), key = d.u(), length = d.u(), hash = d.take(32)
    const bytes = records.take(length, 'E_INDEX')
    check(sha(bytes).equals(hash), 'E_HASH')
    const part = new Cursor(bytes)
    const r = record(part)
    part.done('E_INDEX')
    check(r.kind === kind && r.key === key, 'E_INDEX')
    yield r
  }
  d.done('E_INDEX')
  records.done('E_INDEX')
}
function* stream(header, c) {
  let prev = sha(header)
  while (c.left) {
    const r = record(c)
    prev = sha(prev,r.wire)
    check(prev.equals(c.take(32)), 'E_HASH')
    yield r
    if (r.kind === 0x7f) { c.done(); return }
  }
  fail('E_END')
}

function vector(c, n) {
  limit(n)
  const form = c.byte(), out = []
  if (form === 1) {
    const base = c.u(), width = c.byte()
    check(width <= 64, 'E_VECTOR')
    const data = c.take(Math.ceil(n*width/8))
    const mask = (1n << BigInt(width)) - 1n
    let pending = 0n, bits = 0, p = 0
    for (let i = 0; i < n; ++i) {
      while (bits < width) { pending |= BigInt(data[p++]) << BigInt(bits); bits += 8 }
      const value = base + (pending & mask)
      check(value <= MAX, 'E_VECTOR')
      out.push(value)
      pending >>= BigInt(width)
      bits -= width
    }
    check(!pending, 'E_VECTOR')
  } else {
    check(form === 0 || form === 2, 'E_VECTOR')
    let value = 0n
    for (let i = 0; i < n; ++i) {
      value = form === 0 ? c.u() : value + c.u()
      check(value <= MAX, 'E_VECTOR')
      out.push(value)
    }
  }
  return out
}
function ascending(a) {
  for (let i = 1; i < a.length; ++i) check(a[i-1] < a[i], 'E_ORDER')
  return a
}

class Dataset {
  terms = [null]
  names = new Map()
  quads = new Map()
  assets = []
  assetRows = []
  remaining = BYTES
  remember(node) {
    // Bound expanded representations, including repeated long prefixes and terms.
    const key = JSON.stringify(node)
    this.remaining -= key.length
    check(this.remaining >= 0, 'E_LIMIT')
    return key
  }
  ref(id, roles = 'IBLDT') {
    const term = this.terms[id]
    check(term, 'E_REF')
    check(roles.includes(term[0]), 'E_TERM')
    return term
  }
  graph(id) {
    if (id === 0n) return null
    const name = this.ref(id,'IB')
    this.names.set(this.remember(name),name)
    return name
  }
  triple(s,p,o) { return [this.ref(s,'IB'),this.ref(p,'I'),this.ref(o)] }
  quad(g,s,p,o) {
    const q = [g,...this.triple(s,p,o)]
    this.quads.set(this.remember(q),q)
  }
  prior(c,priors) {
    const form = c.byte()
    check(form <= 1, 'E_PRIOR')
    if (form === 1) {
      const id = c.take(32)
      c.done()
      const pkg = priors.get(id.toString('hex'))
      check(pkg instanceof Uint8Array, 'E_PRIOR')
      limit(pkg.byteLength,BYTES)
      check(sha('ISOT-P1',pkg).equals(id), 'E_PRIOR')
      c = new Cursor(Buffer.from(pkg))
    }
    this.zdict = c.bytes()
    if (this.zdict.length) {
      check(this.zdict.length >= 8 && this.zdict.length <= 131072, 'E_PRIOR')
      check(this.zdict.readUInt32LE() !== 0xec30a437, 'E_PRIOR')
    }
    this.dict(c,true)
    c.done()
  }
  dict(c, prior = false) {
    const n = limit(c.u())
    limit(this.terms.length - 1 + n)
    let prev = Buffer.alloc(0)
    for (let i = 0; i < n; ++i) {
      const tag = c.byte()
      if (prior) check([0,5,7].includes(tag), 'E_PRIOR')
      let node
      if (tag === 0 || tag === 5) {
        const prefix = tag === 5 ? c.u() : 0n
        check(prefix <= prev.length, 'E_TERM')
        const suffix = c.bytes()
        limit(Number(prefix) + suffix.length, BYTES)
        prev = Buffer.concat([prev.subarray(0,Number(prefix)),suffix])
        const iri = text(prev)
        check(/^[A-Za-z][A-Za-z0-9+.\-]*:/.test(iri) && !/[\u0000-\u0020<>"{}|\\^\u0060]/.test(iri), 'E_TERM')
        node = ['I',iri]
      } else if (tag === 1) {
        const num = c.u()
        check(num !== 0n, 'E_TERM')
        node = ['B',String(num)]
      } else if (tag === 2) {
        const dt = this.ref(c.u(),'I')[1]
        check(dt !== RDF+'langString' && dt !== RDF+'dirLangString', 'E_TERM')
        node = ['L',c.string(),dt]
      } else if (tag === 3) {
        const lang = c.string(), dir = c.byte()
        check(/^[a-z]{1,8}(-[a-z0-9]{1,8})*$/.test(lang) && dir <= 2, 'E_TERM')
        node = ['D',c.string(),lang,dir]
      } else if (tag === 4) {
        node = ['T',...this.triple(c.u(),c.u(),c.u())]
        let depth = 0
        for (let t = node; t[0] === 'T'; t = t[3]) limit(++depth,128)
      } else if (tag === 6) {
        const z = c.u()
        node = ['L',String((z >> 1n) ^ -(z & 1n)),XSD+'integer']
      } else if (tag === 7) node = ['L',c.string(),XSD+'string']
      else fail('E_TERM')
      this.remember(node)
      this.terms.push(node)
    }
  }
  graphs(c) {
    const n = limit(c.u())
    for (let i = 0; i < n; ++i) {
      const id = c.u()
      check(id !== 0n, 'E_REF')
      this.graph(id)
    }
  }
  batch(c) {
    this.dict(c)
    this.graphs(c)
    const n = limit(c.u())
    const [g,s,p,o] = Array.from({ length: 4 }, () => vector(c,n))
    for (let i = 0; i < n; ++i) this.quad(this.graph(g[i]),s[i],p[i],o[i])
  }
  group(c) {
    const g = this.graph(c.u()), ns = limit(c.u()), np = limit(c.u())
    check(ns && np, 'E_ORDER')
    const subjects = ascending(vector(c,ns)), predicates = ascending(vector(c,np))
    for (const id of subjects) this.ref(id,'IB')
    for (const id of predicates) this.ref(id,'I')
    return { g, subjects, predicates, index: 0 }
  }
  column(c,{g,subjects},key) {
    const form = c.byte(), n = subjects.length
    check(form <= 1, 'E_VECTOR')
    const rows = form ? vector(c,n).map(x => limit(x + 1n)) : Array(n).fill(1)
    const objects = vector(c, limit(rows.reduce((a,b) => a+b,0)))
    let at = 0
    for (let i = 0; i < n; ++i) {
      const row = ascending(objects.slice(at,at+rows[i]))
      for (const o of row) this.quad(g,subjects[i],key,o)
      at += rows[i]
    }
  }
  asset(c,key) {
    const profile = c.byte(), media = c.string()
    check(profile <= 3 && /^[a-z0-9][a-z0-9.+_-]*\/[a-z0-9][a-z0-9.+_-]*$/.test(media), 'E_PROFILE')
    const source = c.bytes()
    this.assets.push(sha(source).toString('hex'))
    this.assetRows.push([String(key),String(profile),media,source.toString('base64')])
  }
  result() {
    return {
      quads: this.quads.size, names: this.names.size, assets: this.assets, assetRows: this.assetRows,
      logical: { quads: [...this.quads.values()], names: [...this.names.values()] }
    }
  }
}

// Accept one complete standalone value. No provisional results escape on failure.
// External priors are only available from an explicit map of digest hex to bytes.
export function decode(buffer, {priors = new Map()} = {}) {
  limit(buffer.byteLength, BYTES)
  const c = new Cursor(Buffer.isBuffer(buffer) ? buffer : Buffer.from(buffer))
  const h = c.take(8)
  check(h.subarray(0,4).equals(Buffer.from('ISOT')), 'E_MAGIC')
  check(h[4] === 0 && h[5] === 1, 'E_VERSION')
  check(h[6] <= 1, 'E_MODE')
  check(h[7] === 0, 'E_FLAGS')
  const state = new Dataset(), budget = {raw: BYTES}
  let count = 0, assets = 0n
  if (h[6]) {
    let reset = 0n, needsBatch = false
    for (const r of stream(h,c)) {
      limit(++count)
      const b = body(r,budget,state.zdict)
      if (r.kind === 0x20) {
        check(!assets && !needsBatch && r.key === ++reset, 'E_ORDER')
        state.terms = [null]
        state.zdict = undefined
        needsBatch = true
      } else if (r.kind === 0x0f) {
        check(needsBatch && !state.zdict && !r.key, 'E_ORDER')
        state.prior(b,priors)
      } else if (r.kind === 0x21) {
        check(!assets && reset && !r.key, 'E_ORDER')
        state.batch(b)
        needsBatch = false
      } else if (r.kind === 0x30) {
        check(!needsBatch && r.key === ++assets, 'E_ORDER')
        state.asset(b,r.key)
      } else check(r.kind === 0x7f && !r.key && !needsBatch, 'E_ORDER')
      b.done()
    }
  } else {
    let phase = 0x0f, group = null, groups = 0n
    for (const r of archive(h,c)) {
      const b = body(r,budget,state.zdict)
      if (group) {
        check(r.kind === 0x13 && r.key === group.predicates[group.index], 'E_ORDER')
        state.column(b,group,r.key)
        if (++group.index === group.predicates.length) group = null
      } else {
        check(r.kind >= phase, 'E_ORDER')
        phase = r.kind
        if (phase === 0x0f && !state.zdict && !r.key) state.prior(b,priors)
        else if (phase === 0x10 && !r.key) state.dict(b)
        else if (phase === 0x11 && !r.key) state.graphs(b)
        else if (phase === 0x12 && r.key === ++groups) group = state.group(b)
        else if (phase === 0x30 && r.key === ++assets) state.asset(b,r.key)
        else fail('E_ORDER')
      }
      b.done()
    }
    check(!group, 'E_ORDER')
  }
  return state.result()
}

function sorted({quads,names}) {
  const cmp = (a,b) => Buffer.compare(Buffer.from(JSON.stringify(a)),Buffer.from(JSON.stringify(b)))
  return { quads: [...quads].sort(cmp), names: [...names].sort(cmp) }
}
function testPriors() {
  const get = file => readFileSync(new URL('priors/'+file,import.meta.url))
  const {id,sourceSha256,missing} = JSON.parse(get('expected.json').toString('utf8'))
  const pkg = get('sample.pkg'), ext = get('external.itp'), source = get('source.md')
  assert.equal(sha('ISOT-P1',pkg).toString('hex'),id)
  assert.equal(sha(source).toString('hex'),sourceSha256)
  const inline = decode(get('inline.itp'))
  assert.deepEqual(inline.assets,[sourceSha256])
  assert.deepEqual(inline.assetRows,[['1','3','text/markdown',source.toString('base64')]])
  assert.deepEqual(decode(ext,{priors:new Map([[id,pkg]])}),inline)
  assert.equal(missing,'E_PRIOR')
  assert.throws(() => decode(ext), {code:missing})
  const substitute = Buffer.from(pkg)
  substitute[8] ^= 1
  assert.throws(() => decode(ext,{priors:new Map([[id,substitute]])}), {code:missing})
  console.log('Priors passed (inline, external, missing, substituted)')
}
if (import.meta.main) {
  const cases = JSON.parse(readFileSync(new URL('manifest.json',import.meta.url),'utf8'))
  assert.ok(Array.isArray(cases) && cases.length > 0)
  let passed = 0
  for (const {file,error,expected,bytes:length,sha256} of cases) {
    try {
      assert.match(file,/^vectors\/[a-zA-Z0-9_\-.]+$/)
      const bytes = readFileSync(new URL(file,import.meta.url))
      assert.equal(bytes.length,length)
      assert.equal(sha(bytes).toString('hex'),sha256)
      let got, code = null
      try { got = decode(bytes) } catch (e) {
        if (!e.code?.startsWith('E_')) throw e
        code = e.code
      }
      assert.equal(code,error)
      if (!code) {
        for (const k of ['quads','names','assets']) assert.deepEqual(got[k],expected[k])
        if (expected.logical) assert.deepEqual(sorted(got.logical),sorted(expected.logical))
      }
      ++passed
    } catch (e) {
      console.error(file,e.message)
      process.exitCode = 1
    }
  }
  console.log(passed + '/' + cases.length + ' passed (wire, explicit dataset, opaque asset hashes)')
  testPriors()
}
