// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// Run from the repository root. Each edition is an assessment of a mapping.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'

const [binary, out] = process.argv.slice(2)
const source = readFileSync('docs/architecture/format-programme.md','utf8')
const revision = createHash('sha256').update(source).digest('hex')
const rows = source.split('\n').filter(s => /^\| \d+ /.test(s))
assert.equal(rows.length,48)
mkdirSync(out)
const catalog = []
const headings = ['Model','Parts','Reader declarations','Writer declarations','Operations','Open questions']
for (const line of rows) {
  const [label,...cells] = line.slice(1,-1).split('|').map(c => c.trim())
  const id = String(catalog.length + 1)
  assert.equal(cells.length, headings.length)
  assert.ok(label.startsWith(id + ' '))
  const title = label.slice(id.length + 1)
  const folder = resolve(out,id)
  mkdirSync(folder)
  copyFileSync('LICENSES/CC-BY-4.0.txt',folder + '/LICENSE')
  const intro = 'Mapping assessment from the isotrip format programme. Implementation status is unassessed.'
  writeFileSync(folder + '/mapping.md','# ' + title + '\n\n' + intro + '\n\n' +
    headings.map((h,i) => '## ' + h + '\n\n' + cells[i]).join('\n\n') +
    '\n\n© 2026 Blackcat Informatics® Inc. · CC-BY-4.0\n')
  writeFileSync(folder + '/format-spec.tsv',[
    ['edition','urn:isotrip:programme:' + id,'1',title,intro,revision,'LICENSE'],
    ['authoring','.md','application/n-quads'],['document','mapping.md','Definitions','*'],
    ['source','mapping.md']].map(row => row.join('\t')).join('\n') + '\n')
  execFileSync(resolve(binary),['build'],{cwd:folder})
  const [entry] = JSON.parse(readFileSync(folder + '/public/catalog.json'))
  const base = id + '/public'
  catalog.push({...entry, title, path:base + '/edition', print:base,
    agent:{...entry.agent,path:base + '/agent'},
    review:{...entry.review,path:base + '/review'}, search:{...entry.search,path:base + '/search'},
    index:{...entry.index, path:base + '/index'}})
}
for (const file of ['index.html','style.css','reader.wasm','reader.mjs','rights.mjs','host.mjs','worker.mjs','explorer.mjs']) {
  copyFileSync(out + '/1/public/' + file,out + '/' + file)
}
const index = out + '/index.html'
writeFileSync(index,readFileSync(index,'utf8').replace(catalog[0].title + ' <small>', 'Format atlas <small>'))
writeFileSync(out + '/catalog.json',JSON.stringify(catalog))
writeFileSync(out + '/llms.txt','# Format atlas\n\n' +
  catalog.map(e => '- [' + e.title + '](' + e.agent.path + '/overview.md)\n').join(''))
console.log(catalog.length + ' mapping assessments')
