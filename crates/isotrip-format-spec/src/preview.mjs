// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// The publisher supplies the same root and objects as the static host.
async function library(_, limits) {
  const run = await engine(decodeHex(binary))
  function load(folder) {
    return (key, stop, max) => {
      stop?.throwIfAborted()
      const hex = payload[folder + '/' + (key === 'root' ? 'directory' : 'objects/' + key)]
      if (typeof hex !== 'string' || hex.length > 2 * max) throw Error('Missing or oversized object')
      return hex ? decodeHex(hex) : new Uint8Array()
    }
  }
  const book = await open({run, limits, pin:catalog[0].pin, load:load('edition'),
    agent:{pin:catalog[0].agent.pin, load:load('agent')},
    review:{pin:catalog[0].review.pin, load:load('review')},
    searchIndex:{pin:catalog[0].search.pin, load:load('search')},
    index:{pin:catalog[0].index.pin, load:load('index')}})
  return { catalog, edition: async pin => {
    if (pin !== catalog[0].pin) throw Error('Wrong edition')
    return book
  } }
}
