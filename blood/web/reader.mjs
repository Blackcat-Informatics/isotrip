// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// The host supplies bytes. No package string is resolved as a URL.
export async function engine(binary) {
  const { instance } = await WebAssembly.instantiate(binary)
  const api = instance.exports
  api.__wasm_call_ctors()
  const encoder = new TextEncoder()
  const decoder = new TextDecoder('utf-8', { fatal: true })
  return (bytes, request, capacity) => {
    const owned = []
    function reserve(size) {
      if (!size) return 0
      const pointer = api.blood_alloc(size, 16) >>> 0
      if (!pointer) throw Error('Insufficient WebAssembly memory')
      owned.push([pointer, size])
      return pointer
    }
    function copy(data) {
      const at = reserve(data.length)
      new Uint8Array(api.memory.buffer, at, data.length).set(data)
      return [at, data.length]
    }
    try {
      const inputs = [...copy(bytes), ...copy(encoder.encode(JSON.stringify(request)))]
      const at = reserve(capacity)
      const n = api.spec_query(...inputs, at, capacity) >>> 0
      if (!n || n > capacity) throw Error('Response exceeds output limit')
      const value = JSON.parse(decoder.decode(new Uint8Array(api.memory.buffer, at, n)))
      if (typeof value === 'string') throw Error('Reader refused ' + value)
      return value
    } finally {
      for (const block of owned.reverse()) api.blood_free(...block)
    }
  }
}

function decodeHex(text) {
  if (!text.length || text.length % 2 || /[^0-9a-f]/.test(text)) throw Error('Invalid hexadecimal bytes')
  const bytes = new Uint8Array(text.length / 2)
  for (let i=0;i<bytes.length;i++) bytes[i] = Number.parseInt(text.slice(2*i,2*i+2),16)
  return bytes
}

const blank = { id: '', kind: '', text: '', source: '', offset: '', relation: '', target: '', skip: 0, take: 50 }
const defaults = { bytes: 16 * 1024 ** 2, rows: 32768, hits: 1024, output: 8 * 1024 ** 2, cache: 32 * 1024 ** 2 }

export async function open({ run, load, pin, limits = {}, signal, index, review, agent, searchIndex, collections = [] }) {
  const { bytes, rows, hits, output, cache } = { ...defaults, ...limits }
  for (const n of [bytes, rows, hits, output, cache]) {
    if (!Number.isSafeInteger(n) || n <= 0 || n > 0x7fffffff) throw RangeError('Invalid limit')
  }
  const entries = new Map()
  let used = 0
  async function part(key, size, stop, loader = load, request = key) {
    stop?.throwIfAborted()
    if (key !== 'root' && !/^[0-9a-f]{64}$/.test(key)) throw Error('Invalid digest')
    if (size && BigInt(size) > BigInt(bytes)) throw Error('Part exceeds byte limit')
    if (entries.has(key)) {
      const data = entries.get(key)
      if (size && String(data.length) !== size) throw Error('Invalid cached length')
      return data
    }
    const value = await loader(request, stop, bytes)
    stop?.throwIfAborted()
    if (!(value instanceof Uint8Array) || value.length > bytes ||
        (size && String(value.length) !== size)) throw Error('Invalid part length')
    if (value.length <= cache && !entries.has(key)) {
      while (used + value.length > cache) {
        const oldest = entries.keys().next().value
        used -= entries.get(oldest).length
        entries.delete(oldest)
      }
      entries.set(key, value)
      used += value.length
    }
    return value
  }
  async function call(page, hash, data, query, stop, asset = false) {
    stop?.throwIfAborted()
    const result = await run(data, { page, pin: hash, query: { ...blank, take: Math.min(50, hits), ...query }, bytes, rows, hits, asset }, output, stop)
    stop?.throwIfAborted()
    return result
  }
  const root = await part('root', null, signal)
  const all = await call('', pin, root, { take: hits }, signal)
  while (all.entries.length < all.total) {
    const more = await call('', pin, root, { take: hits, skip: all.entries.length }, signal)
    if (!more.entries.length) throw Error('Incomplete directory')
    all.entries.push(...more.entries)
  }
  const [edition, ...pages] = all.entries
  const directory = new Map(pages.map(p => [p.id, Object.freeze(p)]))
  Object.freeze(pages)
  function descriptor(page) {
    if (!directory.has(page)) throw Error('Missing page ' + page)
    return directory.get(page)
  }
  async function query(page, filter = {}, stop) {
    const p = descriptor(page)
    return call(page, p.source, await part(p.source, p.end, stop), filter, stop)
  }
  async function lookup(id, stop) {
    const page = id.split('#', 1)[0]
    const result = await query(page, { id, take: 1 }, stop)
    if (result.total !== 1) throw Error('Missing entry ' + id)
    return result.entries[0]
  }
  async function asset(path, stop) {
    const entry = await lookup('assets#' + path, stop)
    if (entry.kind !== 'asset') throw Error('Invalid asset entry')
    const value = await part(entry.body, entry.end, stop)
    await call('', entry.body, value, {}, stop, true)
    return value.slice()
  }
  // Walkthroughs can give one byte several meanings. Keep the publication
  // order for ties and prefer the narrowest field for direct byte selection.
  async function byteMap(page, stop) {
    const entries = []
    for (;;) {
      const part = await query(page, { skip:entries.length }, stop)
      entries.push(...part.entries)
      if (entries.length === part.total) break
      if (!part.entries.length) throw Error('Incomplete walkthrough ' + page)
    }
    const intro = entries[0]
    if (!intro?.source) throw Error('Missing walkthrough source ' + page)
    const data = await asset(intro.source, stop)
    const fields = entries.filter(e => e.kind === 'field' && e.source === intro.source)
    const narrowest = fields.slice().sort((a,b) => (a.end-a.start) - (b.end-b.start))
    function fieldAt(offset) {
      return narrowest.find(f => offset >= f.start && offset < f.end)
    }
    return { intro, data, fields, fieldAt }
  }
  async function* search(filter, { role, signal: stop } = {}) {
    const needle = new TextEncoder().encode((filter.text || '').replace(/[A-Z]/g, c => c.toLowerCase()))
    if (needle.length > bytes) throw RangeError('Query exceeds byte limit')
    let candidates
    if (searchIndex && needle.length >= 3) {
      candidates = new Set()
      const seen = new Set()
      for await (const entry of members(searchIndex, 'isotrip-search-1', 'filters', stop)) {
        descriptor(entry.label)
        if (seen.has(entry.label)) throw Error('Duplicate search page')
        seen.add(entry.label)
        const bits = decodeHex(entry.body)
        let possible = true
        for (let at = 0; at <= needle.length - 3; at++) {
          const code = (needle[at] * 263 + needle[at+1]) * 263 + needle[at+2]
          const bit = code % (8 * bits.length)
          if (!(bits[bit >>> 3] & (1 << (bit % 8)))) { possible = false; break }
        }
        if (possible) candidates.add(entry.label)
      }
      if (seen.size !== pages.length) throw Error('Incomplete search index')
    }
    for (const page of pages) {
      stop?.throwIfAborted()
      if (candidates && !candidates.has(page.id)) continue
      if (role && page.role !== role) continue
      const result = await query(page.id, filter, stop)
      if (result.total) yield { page, ...result }
    }
  }
  async function supplement(ref, type, key, filter, stop) {
    const contract = { supplement: type, edition_pin: pin }
    async function fetchPart(hash, name, query, size) {
      stop?.throwIfAborted()
      if (!/^[0-9a-f]{64}$/.test(hash)) throw Error('Invalid supplement digest')
      const data = await part(hash, size, stop, ref.load, name ? hash : 'root')
      return call(name, hash, data, { ...query, ...contract }, stop)
    }
    const directory = await fetchPart(ref.pin, '', { take: hits })
    const header = directory.entries[0]
    if (type === 'isotrip-review-1') contract.base_pin = header.body
    let page = directory.entries.slice(1).find(e => e.id === key)
    if (!page && directory.total > directory.entries.length) {
      const match = await fetchPart(ref.pin, '', { id: key, take: 1 })
      page = match.entries[0]
    }
    if (!page && type === 'isotrip-identifiers-1') return { header, entries: [], total: 0 }
    if (!page && type === 'isotrip-review-1' && directory.total === 1) return { header, entries: [], total: 0 }
    if (!page) throw Error('Missing supplement page ' + key)
    const result = await fetchPart(page.source, key, filter, page.end)
    if (result.total > Number(page.label) || (!filter.identifier && !filter.source && String(result.total) !== page.label)) {
      throw Error('Wrong supplement count')
    }
    return { header, ...result }
  }
  async function* members(ref, type, key, stop) {
    let skip = 0
    for (;;) {
      const result = await supplement(ref, type, key, { skip, take: hits }, stop)
      for (const entry of result.entries) {
        stop?.throwIfAborted()
        yield { ...entry, base: result.header.body }
      }
      skip += result.entries.length
      if (skip >= result.total) return
      if (!result.entries.length) throw Error('Incomplete ' + key)
    }
  }
  async function* facts(page, stop) {
    if (!agent) throw Error('Published facts are not installed')
    const subjects = new Map()
    for (;;) {
      const batch = await query(page, { skip: subjects.size, take: hits }, stop)
      for (const { id, kind, label, role } of batch.entries) subjects.set(id, { kind, label, role })
      if (subjects.size === batch.total) break
      if (!batch.entries.length) throw Error('Incomplete edition page')
    }
    for await (const entry of members(agent, 'isotrip-agent-1', page, stop)) {
      const original = subjects.get(entry.id)
      if (original?.kind !== entry.kind || original.label !== entry.label || original.role !== entry.role) {
        throw Error('Stale fact')
      }
      yield { id: entry.id, kind: entry.kind, fact: JSON.parse(entry.body), pin: agent.pin }
    }
  }
  async function* findings(stop) {
    if (!review) throw Error('Editorial review is not installed')
    for await (const entry of members(review, 'isotrip-review-1', 'findings', stop)) {
      const match = /^findings#(current|persistent|new|resolved):(0|[1-9]\d*):(?:0|[1-9]\d*)$/.exec(entry.id)
      if (!match || (match[1] === 'resolved' && !/^[0-9a-f]{64}$/.test(entry.base))) throw Error('Invalid review identity')
      const target = entry.links.find(e => e.relation === 'passage')?.target
      if (match[1] !== 'resolved' && target) descriptor(target.split('#', 1)[0])
      yield { ...entry, target, state: match[1], line: match[2] }
    }
  }
  async function exact(identifier, { signal: stop, skip = 0, take = hits } = {}) {
    if (!index) throw Error('Identifier index is not installed')
    if (!identifier) throw Error('Expected a local identifier')
    const supplementType = 'isotrip-identifiers-1'
    const [bucket] = await call('@partition', pin, new Uint8Array(), {
      supplement: supplementType, identifier
    }, stop)
    const result = await supplement(index, supplementType, bucket, { identifier, skip, take }, stop)
    for (const entry of result.entries) {
      if (entry.body.slice(entry.body.indexOf('#') + 1) !== identifier) throw Error('Wrong indexed target')
      descriptor(entry.body.split('#', 1)[0])
    }
    return result
  }
  async function* claims(subject, stop) {
    await lookup(subject, stop)
    for (const ref of collections) {
      let skip = 0
      for (;;) {
        const result = await supplement(ref, 'isotrip-claims-1', 'claims', { source: subject, skip, take: hits }, stop)
        for (const assertion of result.entries) yield { pin: ref.pin, collection: result.header, assertion }
        skip += result.entries.length
        if (skip >= result.total) break
        if (!result.entries.length) throw Error('Incomplete collection')
      }
    }
  }
  async function* annotations(stop) {
    for (const ref of collections) {
      let skip = 0
      for (;;) {
        const batch = await supplement(ref, 'isotrip-claims-1', 'claims', { skip, take: hits }, stop)
        for (const assertion of batch.entries) {
          stop?.throwIfAborted()
          await lookup(assertion.source, stop)
          yield { pin: ref.pin, collection: batch.header, assertion }
        }
        skip += batch.entries.length
        if (skip >= batch.total) break
        if (!batch.entries.length) throw Error('Incomplete collection')
      }
    }
  }
  return { edition, annotations, pages, descriptor, lookup, query, asset, byteMap, search, exact, claims,
    facts, projected: !!agent, findings, reviewed: !!review, indexed: !!index, annotated: collections.length > 0 }
}
