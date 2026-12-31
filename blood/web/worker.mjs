// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import { engine } from './reader.mjs'

let reader
self.onmessage = async ({ data: { id, binary, args } }) => {
  try {
    if (binary) reader = engine(binary)
    else self.postMessage({ id, value: (await reader)(...args) })
  } catch (error) {
    self.postMessage({ id, error: error.message })
  }
}
