// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

const binary = resolve(process.argv[2])
const cwd = mkdtempSync(resolve(tmpdir(), 'publisher-'))
const read = name => readFileSync(resolve(cwd, name), 'utf8')
const write = (name, value) => writeFileSync(resolve(cwd, name), value)
function run(success, ...args) {
  const result = spawnSync(binary, args, { cwd, encoding: 'utf8' })
  if (result.error) throw result.error
  assert.equal(result.status, success ? 0 : 1, args.join(' ') + result.stderr)
}
try {
  const original = '# Specification\n\n**R-1.** Write a count.\n\nA reader MUST accept X.\n'
  write('one.md', original)
  write('two.md', '# Appendix\n\n**R-1.** Read the count.\n')
  write('LICENSE', 'CC-BY-4.0')
  run(true, 'preview', 'one.md')
  write('NOTICE', '<!--\nSPDX-FileCopyrightText: Example <rights@example.org>\n' +
    'SPDX-License-Identifier: MIT OR Apache-2.0\n-->\n' + original)
  run(true, 'preview', 'NOTICE', '--out', 'notice-preview')
  const printed = read('notice-preview/print.html')
  assert.match(printed, /Copyright<\/strong> · Example &lt;rights@example.org&gt;/)
  assert.match(printed, /License<\/strong> · MIT OR Apache-2.0/)
  assert.doesNotMatch(printed, /SPDX-|&lt;!--|--&gt;/)
  assert.doesNotMatch(read('notice-preview/preview.html'), /from '\.\/rights\.mjs'/)
  write('joined.md', '<!-- SPDX-FileCopyrightText: Example\nSPDX-License-Identifier: MIT -->\nKeep this text.\n')
  run(true, 'preview', 'joined.md', '--out', 'joined')
  assert.match(read('joined/print.html'), /License<\/strong> · MIT[\s\S]*Keep this text\./)
  assert.doesNotMatch(read('joined/print.html'), /SPDX-|&lt;!--|--&gt;/)
  write('rule.md', '<!-- SPDX-License-Identifier: MIT --!>\nA reader MUST accept X.\n\n<!-- SPDX-License-Identifier: Example -->\n')
  run(true, 'preview', 'rule.md', '--out', 'rule')
  assert.match(read('rule/print.html'), /License<\/strong> · MIT[\s\S]*MUST accept X\.[\s\S]*SPDX-License-Identifier: Example/)
  assert.doesNotMatch(read('rule/print.html'), /SPDX-License-Identifier: MIT/)
  run(true, 'init', '.')
  run(false, 'build')
  const project = read('format-spec.tsv').replace(/^edition.*$/m,
    'edition\turn:sample:spec\t1\tSpec\tExample\tlocal\tLICENSE')
  write('PROVENANCE','original')
  write('format-spec.tsv', project + 'source\tPROVENANCE\nmetadata\tlocal\turn:record\tMetadata only\n')
  write('private.md', 'Omitted')
  write('one.md',original + '\n```\nstart = count\n```\n\n| count | 42 |\n')
  run(true, 'build')
  run(true, 'build', '--out', 'again')
  const pin = read('public/edition/root.sha256')
  assert.equal(pin, read('again/edition/root.sha256'))
  assert.equal(read('again/index/root.sha256'), read('public/index/root.sha256'))
  write('one.md', original.replace('accept', 'reject') + '\n[Absent](missing.md)\n')
  run(false, 'check', '--standards', '--base', 'public')
  assert.match(read('check/print.html'), /Unresolved/)
  assert.match(read('check/print.html'), /Text changes[\s\S]*start = count/)
  assert.match(read('check/print.html'), /Text changes[\s\S]*count \| 42/)
  assert.match(read('check/print.html'), /Text changes[\s\S]*MUST accept X/)
  write('format-spec.tsv', project + 'pinned\tprivate.md\twrong\tlocal\turn:source\tCC0\n')
  run(false, 'build', '--out', 'wrong')
  const notes = 'collection\turn:sample:notes\t1\turn:group\t' + pin + '\tCC0\tReading\n' +
    ['interpretation','dispute','translation'].map((status,i) =>
      [i,'asset',status,'one.md#R-1','urn:evidence',['accept','reject','lire'][i]].join('\t')).join('\n')
  write('notes', notes.replace(pin, '0'.repeat(64)))
  run(false, 'annotate', 'public/edition', 'notes', '--out', 'notes-site')
  write('notes', notes.replace('Reading','A'.repeat(10000)) + '\n' +
    Array.from({length:60},(_,i)=>[i+10,'test','translation','one.md#R-1','urn:source','read'].join('\t')).join('\n'))
  run(false, 'annotate','public/edition','notes','--limit','32768','--out','large')
  write('notes', notes)
  run(true, 'annotate', 'public/edition', 'notes', '--out', 'notes-site')
  const { engine, open } = await import(pathToFileURL(resolve(cwd,'public/reader.mjs')))
  const wasm = readFileSync(resolve(cwd,'public/reader.wasm'))
  let reads = 0
  function mount(folder) {
    return { pin: read(folder + '/root.sha256'), load(key) {
      reads++
      return readFileSync(resolve(cwd,folder,key === 'root' ? 'directory' : 'objects/' + key))
    } }
  }
  const options = { ...mount('public/edition'), run: await engine(wasm), index: mount('public/index') }
  const book = await open({ ...options, collections: [mount('notes-site')] })
  assert.equal(book.pages.some(p => p.id === 'private.md'), false)
  reads = 0
  const matches = await book.exact('R-1')
  assert.equal(matches.total, 2)
  await book.lookup(matches.entries[0].body)
  assert.equal(reads, 3)
  const statuses = []
  for await (const { assertion } of book.claims('one.md#R-1')) statuses.push(assertion.label)
  assert.deepEqual(statuses, ['interpretation','dispute','translation'])
  for (const key of ['public/index','notes-site']) {
    write(key + '/directory', 'damaged')
    const broken = await open({ ...options, collections: [mount('notes-site')] })
    await assert.rejects(key === 'notes-site' ? broken.claims('one.md#R-1').next() : broken.exact('R-1'))
  }
  console.log('Verified publication, source selection, comparisons, claims and index integrity')
} finally {
  rmSync(cwd, { recursive: true, force: true })
}
