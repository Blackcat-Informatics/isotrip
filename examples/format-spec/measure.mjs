// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// Measure a cold command per request against the complete reference library.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { readFileSync as read } from 'node:fs'
import { resolve } from 'node:path'
import { engine, open } from '../../blood/web/reader.mjs'

const [program, library, atlas] = process.argv.slice(2).map(p => resolve(p))
const results = []
function request(site, ...args) {
  const start = performance.now()
  const run = spawnSync(program, ['query', ...args, '--catalog', site + '/catalog.json', '--json', '--stats'],
    { env: { PATH: '' } })
  const ms = performance.now() - start
  assert.equal(run.status, 0, String(run.stderr))
  const answer = JSON.parse(run.stdout)
  assert.equal(answer.status, 'ok')
  results.push({ task: args.join(' '), ms, bytes: run.stdout.length, read: Number(String(run.stderr).match(/bytes_read=(\d+)/)[1]) })
  return { ...answer, records: answer.rows.map(row => Object.fromEntries(answer.columns.map((c,i) => [c,row[i]]))) }
}
const list = request(library, 'list')
assert.equal(list.rows.length, 3)
const [current] = JSON.parse(read(library + '/catalog.json'))
assert.equal(current.pin, '33fcb1cbb5c49fad9c56f7e055751743614d6ee92c44530f9150297726c93727')
assert.equal(list.records[2].pin, '7b8fc67eb60071c96ebfacd669549ac0cf7cd314632a8e802d3f88110e6e27d5')
const book = await open({pin:current.pin,run:await engine(read(library + '/reader.wasm')),
  load:key=>read(library + '/current/' + (key==='root'?'directory':'objects/'+key))})
const page = 'docs/v2/P5.md'
const raw = await book.asset(page)
const full = await book.query(page,{kind:'requirement',text:'commit'})
const rules = request(library,'search','commit','--edition','current','--kind','requirement','--page',page,'--budget','4096')
assert.equal(rules.omitted,0)
assert.equal(rules.rows.length,9)
assert.ok(results.at(-1).bytes <= 4096)
assert.deepEqual(rules.records.map(r=>r.id),full.entries.map(r=>r.id))
const correct = r => r.exact==='yes' && r.source===page && raw.subarray(Number(r.start),Number(r.end)).toString()===r.text
const brief = request(library,'explain','P5-5','--edition','current')
const citations = [...rules.records,brief.records[0]]
assert.equal(brief.citations.current,current.pin)
assert.equal(brief.records[0].id,page+'#P5-5')
for (const id of [page+'#P5-3',page+'#P5-8',page+'#21-the-record','walk/01#count','witness/P5#2901']) {
  assert.ok(brief.records.some(r=>r.id===id),id)
}
assert.ok(brief.gaps.some(s=>s.includes('No observed result')))
const unsupported = brief.records.filter(r=>r.kind==='witness' && r.exact==='yes')
assert.ok(request(library,'inspect','walk/03','--byte','640','--edition','current').records.some(r=>r.id==='walk/03#locator'))
const writer = request(library,'implement','--profile','PF-stream','--actor','writer','--edition','current')
assert.ok(writer.records.some(r=>r.id.endsWith('#PF-stream-4')))
assert.ok(request(library,'compare','--base','draft','--edition','current').omitted>0)
assert.equal(request(atlas,'list','--budget','32768').records.length,48)
for (const [site,a,b] of [[library,'current','isotrip'],[atlas,'CSV','JSON']]) {
  const comparison = request(site,'compare','--base',a,'--edition',b)
  assert.ok(comparison.gaps.some(s=>s.includes('unknown')))
  unsupported.push(...comparison.records.filter(r=>['unchanged','changed','equivalent'].includes(r.relation)))
}
assert.equal(unsupported.length,0)
assert.ok(citations.every(correct))
const overview = read(library+'/current/agent/overview.md','utf8')
assert.ok(read(library+'/llms.txt','utf8').includes('current/agent/overview.md'))
const guide = read(library+'/current/agent/'+overview.match(/\[docs\/v2\/P5\.md\]\((\w+\.md)\)/)[1],'utf8')
const rule = guide.split('## '+page+'#P5-5 ·')[1].split('\n## ')[0]
for (const id of ['walk/01#count','witness/P5#2901']) {
  const link = rule.split('['+id+'](')[1].split(')')[0]
  const [file,anchor] = link.split('#')
  assert.ok(read(library+'/current/agent/'+file,'utf8').includes('id="'+anchor+'"'))
}
console.log(JSON.stringify({queries:results.length,fullBytes:Buffer.byteLength(JSON.stringify(full)),
  correctCitations:citations.filter(correct).length,citations:citations.length,unsupported:unsupported.length,results},null,2))
