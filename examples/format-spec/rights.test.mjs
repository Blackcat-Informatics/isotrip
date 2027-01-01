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
  const values = fields => fields.map(({ name, value }) => ({ name, value }))
  for (const entries of [separate, ['<!--', ...lines, '-->'], ['<!-- ' + lines[0], lines[1] + ' -->']]) {
    const source = entries.join('\r\n') + '\r\n' + body
    const header = notices(source)
    assert.deepEqual(values(header.tags), tags)
    assert.equal(header.body, body)
    for (const kind of ['paragraph', 'rationale', 'obligation', 'requirement']) {
      const entry = { kind, start: 0, end: Buffer.byteLength(source) }
      const notice = noticeEntry(entry, header)
      assert.deepEqual(values(notice.tags), tags)
      assert.equal(notice.body, body)
      assert.equal(noticeEntry({ ...entry, start: header.end }, header), null)
    }
    assert.equal(noticeEntry({ kind: 'code', start: 0 }, header), null)
  }
  const prefix = '<!-- ' + lines[0] + ' -->\n'
  const bodyText = 'A reader MUST follow **R-1**.'
  const joined = prefix + bodyText
  const citation = { text: 'R-1', target: 'rules#R-1' }
  const tail = [{ style: 'p', text: '' }, { text: 'A reader MUST follow ' }, { style: 'strong', text: '' },
    citation, { style: '/', text: '' }, { text: '.' }, { style: '/', text: '' }]
  const entry = { kind: 'obligation', body: joined, start: 0, end: Buffer.byteLength(joined),
    runs: [{ text: prefix, style: 'literal' }, ...tail] }
  assert.deepEqual(noticeEntry(entry, notices(joined)).runs,
    [{ text: '\n', style: 'literal' }, ...tail])
  const alternate = '<!-- ' + lines[1] + ' --!>See the license.'
  assert.equal(notices(alternate).body, 'See the license.')
  assert.equal(notices(alternate).tags[0].value, tags[1].value)
  assert.equal(notices('<!-- editorial comment -->\n' + body).tags.length, 0)
})
