// isotrip 0.2 • bounded Stream and Compact demonstration. Web Crypto verifies records,
// WebAssembly unpacks their columns and JS resolves IDs into a TriG display.
// This deliberately accepts a small subset. No network or DOM operations.
import {unpack} from '../packed.mjs'

const check = (ok, code) => { if (!ok) throw Object.assign(new Error(code), {code}) }
const limit = (n, cap) => { check(n <= cap, 'E_LIMIT'); return Number(n) }
const sha = async bytes => new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
const hex = bytes => Array.from(bytes, x => x.toString(16).padStart(2,'0')).join('')
const utf8 = new TextDecoder('utf-8', {fatal:true, ignoreBOM:true})
const string = bytes => {
  try { return utf8.decode(bytes) } catch { check(false, 'E_UTF8') }
}

class Cursor {
  constructor(bytes) { this.bytes = bytes; this.at = 0 }
  get left() { return this.bytes.length - this.at }
  take(n) {
    check(n <= this.left, 'E_EOF')
    const start = this.at
    this.at += n
    return this.bytes.subarray(start, this.at)
  }
  byte() { return this.take(1)[0] }
  u() {
    let n = 0n
    for (let i = 0; i < 10; i++) {
      const b = this.byte()
      check((i < 9 || b === 1) && (!i || b !== 0), 'E_VARINT')
      n |= BigInt(b & 127) << BigInt(7*i)
      if (b < 128) return n
    }
  }
  blob() { return this.take(limit(this.u(), 65536)) }
  vector(n, widths) {
    const form = this.byte()
    if (form !== 1) {
      check(form === 0 || form === 2, 'E_VECTOR')
      widths.push(form === 0 ? 'U' : 'gap')
      let prev = 0n
      return Array.from({length:n}, () => {
        prev = this.u() + (form === 2 ? prev : 0n)
        check(prev < 1n << 64n, 'E_VECTOR')
        return prev
      })
    }
    const base = this.u(), width = this.byte()
    check(width <= 64, 'E_VECTOR')
    widths.push(width)
    return unpack(base, width, n, this.take(Math.ceil(n*width/8)))
  }
}

// Restrict IRIs to a simple ASCII subset. Display literals as escaped text.
function terms(c, table) {
  const count = limit(c.u(), 1024 - table.length + 1)
  let prev = new Uint8Array()
  for (let i = 0; i < count; ++i) {
    const tag = c.byte()
    if (tag === 7) {
      const bytes = c.blob()
      limit(bytes.length, 1024)
      const literal = JSON.stringify(string(bytes)).replace(/[\u007f-\u{10ffff}]/gu, x => {
        const code = x.codePointAt(0)
        return code > 65535 ? '\\U' + code.toString(16).padStart(8,'0')
                            : '\\u' + code.toString(16).padStart(4,'0')
      })
      table.push(literal)
    } else {
      check(tag === 0 || tag === 5, 'E_SUBSET')
      const prefix = tag === 5 ? c.u() : 0n
      check(prefix <= prev.length, 'E_TERM')
      const suffix = c.blob()
      const iri = new Uint8Array(limit(Number(prefix) + suffix.length, 1024))
      iri.set(prev.subarray(0, Number(prefix)))
      iri.set(suffix, Number(prefix))
      prev = iri
      const value = string(iri)
      check(/^urn:[A-Za-z0-9._:~-]+$/.test(value), 'E_SUBSET')
      table.push('<' + value + '>')
    }
  }
}

export async function inspect(bytes, progress = () => {}) {
  limit(bytes.length, 65579)
  const c = new Cursor(bytes), h = c.take(8)
  check(hex(h.subarray(0,4)) === '49534f54', 'E_MAGIC')
  check(h[4] === 0 && h[5] === 2, 'E_VERSION')
  check(h[6] === 1 || h[6] === 2, 'E_SUBSET')
  const compact = h[6] === 2
  if (!compact) limit(bytes.length,65536)
  check(h[7] === 0, 'E_FLAGS')
  let chain = compact ? null : await sha(h), reset = false, batches = 0, records = 0, events = 0
  const table = [null], graphs = new Map([['',new Set()]])
  function ref(id, object = false) {
    const t = table[id]
    check(t, 'E_REF')
    check(object || t.startsWith('<'), 'E_TERM')
    return t
  }
  function graph(id) {
    const g = ref(id)
    if (!graphs.has(g)) graphs.set(g, new Set())
    return graphs.get(g)
  }
  function quad(g,s,p,o) {
    const target = g ? graph(g) : graphs.get('')
    target.add(ref(s) + ' ' + ref(p) + ' ' + ref(o,true) + ' .')
  }
  function batch(body, widths, rows = false) {
    ++batches
    terms(body, table)
    const names = limit(body.u(), 1024 - events)
    events += names
    for (let i = 0; i < names; ++i) graph(body.u())
    const n = limit(body.u(), 1024 - events)
    events += n
    if (rows) {
      for (let i = 0; i < n; ++i) quad(body.u(),body.u(),body.u(),body.u())
    } else {
      const [g,s,p,o] = Array.from({length:4}, () => body.vector(n, widths))
      for (let i = 0; i < n; ++i) quad(g[i],s[i],p[i],o[i])
    }
  }
  function result() {
    const lines = []
    let quads = 0
    for (const [g, triples] of graphs) {
      quads += triples.size
      if (g && !triples.size) { lines.push(g + ' {}'); continue }
      if (g) lines.push(g + ' {')
      for (const triple of triples) lines.push((g ? '  ' : '') + triple)
      if (g) lines.push('}')
    }
    return {quads, names:graphs.size - 1, terms:table.length - 1, batches,
            mode:compact ? 'Compact' : 'Stream', bytes:bytes.length,
            final:hex(chain), trig:lines.join('\n') + (lines.length ? '\n' : '')}
  }
  if (compact) {
    const body = new Cursor(c.blob())
    const prefix = bytes.subarray(0,c.at)
    const receipt = c.take(32)
    check(!c.left, 'E_TRAILING')
    chain = await sha(prefix)
    check(chain.every((v,i) => receipt[i] === v), 'E_HASH')
    const widths = []
    let name = 'EMPTY'
    if (body.left) {
      const selector = body.byte()
      check(selector === 0 || selector === 1, 'E_SUBSET')
      name = selector === 0 ? 'ROWS' : 'BATCH'
      batch(body, widths, selector === 0)
      check(!body.left,'E_TRAILING')
    }
    progress({name, start:0, end:c.at, widths, digest:hex(chain)})
    return result()
  }
  while (c.left) {
    limit(++records, 256)
    const start = c.at, kind = c.byte(), key = c.u(), codec = c.byte()
    const raw = c.u(), body = new Cursor(c.blob())
    const input = new Uint8Array(32 + c.at - start)
    input.set(chain)
    input.set(bytes.subarray(start, c.at), 32)
    const receipt = c.take(32)
    chain = await sha(input)
    check(chain.every((v,i) => receipt[i] === v), 'E_HASH')
    check(codec === 0, 'E_SUBSET')
    check(raw === BigInt(body.left), 'E_LENGTH')
    const widths = []
    if (kind === 0x20) {
      check(!reset, 'E_SUBSET')
      check(key === 1n, 'E_ORDER')
      reset = true
    } else if (kind === 0x21) {
      check(reset && key === 0n, 'E_ORDER')
      batch(body, widths)
    } else {
      check(kind === 0x7f, 'E_SUBSET')
      check(key === 0n && (!reset || batches), 'E_ORDER')
      check(!c.left, 'E_TRAILING')
    }
    check(!body.left, 'E_TRAILING')
    const name = kind === 0x20 ? 'RESET' : kind === 0x21 ? 'BATCH' : 'END'
    progress({name, start, end:c.at, widths, digest:hex(chain)})
    if (kind === 0x7f) return result()
  }
  check(false, 'E_END')
}

// Compare these two specific fixtures. Identical renderings are sufficient
// here because they share term spellings and graph order, and have no blanks.
export async function compareSample(compact, stream, progress) {
  const primary = await inspect(compact, progress)
  const reference = await inspect(stream)
  check(primary.mode === 'Compact' && reference.mode === 'Stream' &&
        primary.trig === reference.trig, 'E_COMPARISON')
  return {...primary, streamBytes:reference.bytes, streamDigest:reference.final}
}

if (typeof WorkerGlobalScope !== 'undefined' && self instanceof WorkerGlobalScope) {
  self.onmessage = async ({data}) => {
    try {
      const progress = record => self.postMessage({record})
      const bytes = new Uint8Array(data.input)
      const result = data.reference
        ? await compareSample(bytes, new Uint8Array(data.reference), progress)
        : await inspect(bytes, progress)
      self.postMessage({result})
    } catch (e) { self.postMessage({error:e.code || 'E_RUNTIME'}) }
  }
}
