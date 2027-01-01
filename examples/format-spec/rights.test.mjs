// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import test from 'node:test'
import assert from 'node:assert/strict'
import { notices, noticeEntry } from '../../blood/web/rights.mjs'

test('single and grouped notices retain the rights holder and full license expression', () => {
  const lines = ['SPDX-FileCopyrightText: 2026 Example <rights@example.org>',
    'SPDX-License-Identifier: MIT OR Apache-2.0']
  const tags = [{ name: 'Copyright', value: '2026 Example <rights@example.org>' },
    { name: 'License', value: 'MIT OR Apache-2.0' }]
  const body = '# Licensing\n\n```text\n' + lines[1] + '\n```'
  const separate = lines.map(line => '<!-- ' + line + ' -->')
  for (const entries of [separate, ['<!--', ...lines, '-->']]) {
    assert.deepEqual(notices(entries.join('\r\n') + '\r\n' + body), { tags, body })
    assert.deepEqual(entries.map(text => noticeEntry({ kind: 'paragraph', body: text })).filter(Boolean), tags)
  }
  assert.equal(noticeEntry({ kind: 'code', body: lines[1] }), null)
  assert.equal(notices('<!-- editorial comment -->\n' + body).tags.length, 0)
})
