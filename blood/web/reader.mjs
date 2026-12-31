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

const blank = { id: '', kind: '', text: '', source: '', offset: '', relation: '', target: '', skip: 0, take: 50 }
const defaults = { bytes: 16 * 1024 ** 2, rows: 32768, hits: 1024, output: 8 * 1024 ** 2, cache: 32 * 1024 ** 2 }

export async function open({ run, load, pin, limits = {}, signal, index, collections = [] }) {
  const { bytes, rows, hits, output, cache } = { ...defaults, ...limits }
  for (const n of [bytes, rows, hits, output, cache]) {
    if (!Number.isSafeInteger(n) || n <= 0 || n > 0x7fffffff) throw RangeError('Invalid limit')
  }
  const entries = new Map()
  let used = 0
  async function part(key, size, stop) {
    stop?.throwIfAborted()
    if (key !== 'root' && !/^[0-9a-f]{64}$/.test(key)) throw Error('Invalid digest')
    if (size && BigInt(size) > BigInt(bytes)) throw Error('Part exceeds byte limit')
    if (entries.has(key)) {
      const data = entries.get(key)
      if (size && String(data.length) !== size) throw Error('Invalid cached length')
      return data
    }
    const value = await load(key, stop, bytes)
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
  async function* search(filter, { role, signal: stop } = {}) {
    for (const page of pages) {
      if (role && page.role !== role) continue
      const result = await query(page.id, filter, stop)
      if (result.total) yield { page, ...result }
    }
  }
  async function supplement(ref, type, key, filter, stop) {
    const contract = { supplement: type, edition_pin: pin }
    async function fetchPart(hash, name, query) {
      stop?.throwIfAborted()
      if (!/^[0-9a-f]{64}$/.test(hash)) throw Error('Invalid supplement digest')
      const data = await ref.load(name ? hash : 'root', stop, bytes)
      if (!(data instanceof Uint8Array) || data.length > bytes) throw Error('Invalid supplement size')
      return call(name, hash, data, { ...query, ...contract }, stop)
    }
    const directory = await fetchPart(ref.pin, '', { take: hits })
    const header = directory.entries[0]
    let page = directory.entries.slice(1).find(e => e.id === key)
    if (!page && directory.total > directory.entries.length) {
      const match = await fetchPart(ref.pin, '', { id: key, take: 1 })
      page = match.entries[0]
    }
    if (!page && type === 'isotrip-identifiers-1') return { header, entries: [], total: 0 }
    if (!page) throw Error('Missing claims page')
    return { header, ...await fetchPart(page.source, key, filter) }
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
  return { edition, pages, descriptor, lookup, query, asset, search, exact, claims,
    indexed: !!index, annotated: collections.length > 0 }
}
