// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import { open } from './reader.mjs'

// Only the host catalog selects directories and authorizes edition digests.
async function read(path, signal, max) {
  const reply = await fetch(path, { signal })
  if (!reply.ok) throw Error('Unavailable material at ' + path)
  const stream = reply.body.getReader()
  let length = 0
  const pieces = []
  for (;;) {
    const { value, done } = await stream.read()
    if (done) break
    length += value.length
    if (length > max) {
      await stream.cancel()
      throw Error('Response exceeds byte limit')
    }
    pieces.push(value)
  }
  const bytes = new Uint8Array(length)
  let offset = 0
  for (const piece of pieces) { bytes.set(piece, offset); offset += piece.length }
  return bytes
}

function runner(binary) {
  const worker = new Worker(new URL('./worker.mjs', import.meta.url), { type: 'module' })
  const waiting = new Map()
  let serial = 0
  worker.postMessage({ binary })
  worker.onmessage = ({ data }) => {
    const pending = waiting.get(data.id)
    if (!pending) return
    pending.finish()
    if (data.error) pending.reject(Error(data.error))
    else pending.resolve(data.value)
  }
  worker.onerror = event => {
    for (const pending of waiting.values()) {
      pending.finish()
      pending.reject(Error(event.message))
    }
  }
  return (bytes, req, output, signal) => new Promise((resolve, reject) => {
    signal?.throwIfAborted()
    const id = ++serial
    function finish() {
      signal?.removeEventListener('abort', abort)
      waiting.delete(id)
    }
    function abort() { finish(); reject(signal.reason) }
    signal?.addEventListener('abort', abort)
    waiting.set(id, { resolve, reject, finish })
    worker.postMessage({ id, args: [bytes, req, output] })
  })
}

export async function library(base = new URL('./', import.meta.url), limits = {}, expected) {
  const bytes = await read(new URL('catalog.json', base), null, limits.catalog ?? 16777216)
  if (expected !== undefined) {
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
    if (Array.from(digest, b => b.toString(16).padStart(2, '0')).join('') !== expected) {
      throw Error('Unexpected publication catalog')
    }
  }
  const catalog = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes))
  const run = runner(await read(new URL('reader.wasm', base), null, limits.wasm ?? 4194304))
  const books = new Map()
  async function edition(pin, signal) {
    if (books.has(pin)) return books.get(pin)
    const item = catalog.find(entry => entry.pin === pin)
    if (!item) throw Error('This edition is not installed')
    function mounted(ref) {
      const load = (key, stop, max) => read(new URL(ref.path + '/' + (key === 'root' ? 'directory' : 'objects/' + key), base), stop, max)
      return { pin: ref.pin, load }
    }
    const book = await open({ ...mounted(item), run, limits, signal, index: item.index && mounted(item.index),
      agent: item.agent && mounted(item.agent), review: item.review && mounted(item.review), searchIndex: item.search && mounted(item.search),
      collections: (item.collections || []).map(mounted) })
    books.set(pin, book)
    return book
  }
  return { catalog, edition }
}
