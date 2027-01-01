// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import { reading, reference } from './reading.mjs'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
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
  return result.stderr
}
// The native query, export and verification commands own no runtime dependencies.
function native(...args) {
  const result = spawnSync(binary,args,{cwd,encoding:'utf8',env:{PATH:''}})
  assert.equal(result.status,0,args.join(' ') + result.stderr)
  return result.stdout
}
function query(folder,...args) {
  const response = JSON.parse(native('query',...args,'--catalog',folder + '/catalog.json','--json'))
  response.items = response.rows.map(row=>Object.fromEntries(response.columns.map((name,i)=>[name,row[i]])))
  return response
}
try {
  const original = '# Specification\n\n**R-1.** Write a count.\n\nA reader MUST accept X.\n'
  write('one.md', original)
  write('two.md', '# Appendix\n\n**R-1.** Read the count.\n')
  write('LICENSE', 'CC-BY-4.0')
  run(true, 'init', '.')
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
  const title = query('public','list').items[0].title
  assert.equal(query('public','list','--edition',title).items[0].pin,pin)
  assert.equal(pin, read('again/edition/root.sha256'))
  assert.equal(read('again/index/root.sha256'), read('public/index/root.sha256'))
  write('one.md', original.replace('accept', 'reject') + '\n' +
    ['Absent','Again'].map(label=>reference(label,'missing.md')).join('\n') + '\n')
  write('format-spec.tsv',read('format-spec.tsv').replace('spec\t1\tSpec','spec\t2\tSpec'))
  const diagnostics = run(false,'check','--standards','--base','public')
  assert.match(diagnostics,/one\.md:7 .*error broken-reference/)
  const findings = dir => JSON.parse(read(dir + '/review.sarif')).runs[0].results
  assert.ok(query('check','review','--severity','error').items.some(r=>r.kind==='broken-reference'))
  assert.ok(query('check','review','--severity','warning','--kind','positive-case').items.length)
  assert.equal(query('check','explain','R-1').status,'unsupported')
  assert.equal(query('check','list','--edition','Spec').items[0].revision,'2')
  assert.match(read('check/llms.txt'),/review\.md[\s\S]*changes\.md/)
  assert.match(read('check/changes.md'),/MUST accept X/)
  assert.match(read('check/changes.md'),/MUST reject X/)
  assert.match(read('check/review.md'),/broken-reference/)
  const broken = findings('check').find(r=>r.ruleId==='broken-reference')
  assert.equal(broken.properties.state,'new')
  const region = broken.locations[0].physicalLocation.region
  assert.equal(region.startLine,7)
  assert.match(read('one.md').slice(region.byteOffset,region.byteOffset+region.byteLength),/missing\.md/)
  assert.ok(read('check/print.html').includes('href="#'+encodeURIComponent(broken.properties.passage)+'"'))
  const job = spawnSync(process.execPath,[resolve(binary,'../annotations.mjs'),'check/review.sarif','format-spec.tsv'],
    {cwd,encoding:'utf8',env:{...process.env,GITHUB_STEP_SUMMARY:resolve(cwd,'summary')}})
  assert.equal(job.status,0,job.stderr)
  assert.match(job.stdout,/::error title=broken-reference,file=one\.md,line=7::/)
  assert.match(read('summary'),/error 2/)
  assert.deepEqual(findings('check').filter(r=>r.ruleId==='broken-reference')
    .map(r=>r.locations[0].physicalLocation.region.startLine),[7,8])
  run(true,'build','--out','damaged','--base','public','--standards')
  write('one.md',original)
  run(true,'check','--out','repaired','--standards','--base','damaged')
  assert.ok(findings('repaired').some(r=>r.ruleId==='broken-reference' && r.properties.state==='resolved'))
  assert.ok(findings('repaired').some(r=>r.properties.state==='persistent'))
  run(false,'check','--out','strict','--standards','--strict')
  assert.ok(findings('strict').some(r=>r.level==='warning'))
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
  write('observation',notes.replace('interpretation','observation'))
  run(true,'annotate','public/edition','observation','--out','public/observed')
  const collection = read('public/observed/root.sha256')
  const catalog = JSON.parse(read('public/catalog.json'))
  catalog[0].collections = [{path:'observed',pin:collection}]
  write('public/catalog.json',JSON.stringify(catalog))
  const subject = ['evidence','one.md#R-1','--depth','0']
  const gap = result => result.gaps.some(g=>g.includes('No observed result'))
  assert.ok(gap(query('public',...subject)))
  const authorized = query('public',...subject,'--collection',collection)
  assert.ok(authorized.items.some(r=>r.relation==='independent claim' && r.label==='observation'))
  assert.ok(!gap(authorized))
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
  function edition(folder,limits) {
    return open({ ...mount(folder+'/edition'), run:options.run, limits,
      agent:mount(folder+'/agent'),review:mount(folder+'/review'),searchIndex:mount(folder+'/search') })
  }
  const prior = await edition('damaged',{hits:1})
  const items = await Array.fromAsync(prior.findings())
  const error = items.find(f=>f.kind==='broken-reference')
  assert.equal(error.target,broken.properties.passage)
  assert.equal(error.line,'7')
  assert.equal(error.body,broken.message.text)
  assert.equal(error.start,String(region.byteOffset))
  assert.equal(items.length,findings('damaged').length)
  const stale = await open({...options,review:mount('damaged/review'),searchIndex:mount('damaged/search')})
  await assert.rejects(stale.findings().next())
  await assert.rejects(stale.search({text:'count'}).next())
  const batch = { collection:'urn:study', revision:'1', author:'urn:writer',pin,license:'CC0',scope:'Example',
    notes:['one','two'].map(name=>({id:name+'#R-1',target:name+'.md#R-1',module:'semantics',status:'dispute',
      evidence:'urn:source',body:'First line\nSecond line'})) }
  write('notes.json',JSON.stringify(batch))
  run(true,'annotate','public/edition','notes.json','--out','batch')
  const competing = await open({...options,limits:{hits:1},collections:[mount('batch'),mount('notes-site')]})
  assert.equal((await Array.fromAsync(competing.annotations())).length,5)
  assert.equal((await Array.fromAsync(competing.claims('one.md#R-1'))).length,4)
  reading(resolve(cwd,'demo'))
  const args = ['--project','demo/format-spec.tsv','--standards']
  run(true,'build',...args,'--out','guide')
  run(true,'refs','guide/edition','--out','refs')
  assert.match(read('refs/references.tsv'),/optional#example\texample/)
  assert.match(read('guide/print.html'),/<thead>[\s\S]*<th>Bit<\/th>/)
  const guide = await edition('guide',{hits:2})
  assert.equal(read('guide/edition/root.sha256'),'819ae414bb8b1682ea03f4d67ca4c94876694c503f169f7684ac3a2237e6f5fe')
  assert.ok(read('guide/llms.txt').includes('agent/overview.md'))
  const facts = await Array.fromAsync(guide.facts('required'))
  const bit = query('guide','inspect','required','--bit','33')
  assert.equal(bit.supplements['edition/agent'][1],'isotrip-agent-1')
  assert.equal(bit.supplements['edition/agent'][4],bit.citations.edition)
  assert.match(bit.context,/0x55, bit 33 = 0/)
  const absent = bit.items.find(r=>r.id==='required#field-1-1')
  assert.equal(absent.fact.refused,true)
  assert.equal(absent.fact.value,null)
  assert.deepEqual(absent.fact,facts.find(r=>r.id===absent.id).fact)
  assert.ok(bit.items.some(r=>r.fact?.admission==='E_EXCLUDED'))
  const octet = query('guide','inspect','optional','--byte','4')
  assert.equal(octet.items.filter(r=>r.relation==='overlap').length,4)
  assert.equal(octet.items[0].fact.admission,'accepted')
  assert.ok(octet.items.some(r=>r.id==='reading.md#R-1' && r.exact==='yes'))
  assert.equal(query('guide','explain','example').status,'ambiguous')
  assert.equal(query('guide','explain','missing').status,'missing')
  assert.equal(query('guide','search','missing-word').status,'empty')
  const first = query('guide','search','--kind','field','--budget','1100')
  assert.ok(first.cursor && first.omitted>0)
  const rest = query('guide','search','--kind','field','--cursor',first.cursor)
  assert.equal(rest.items.length,first.omitted)
  run(false,'query','search','different','--catalog','guide/catalog.json','--cursor',first.cursor)
  const digest = native('export','--catalog','guide/catalog.json','--out','knowledge').trim()
  native('verify','knowledge','--pin',digest)
  const rows = read('knowledge/records-0.jsonl')
  write('knowledge/records-0.jsonl','damaged')
  run(false,'verify','knowledge','--pin',digest)
  const sha = data => createHash('sha256').update(data).digest('hex')
  const manifest = JSON.parse(read('knowledge/manifest.json'))
  function rejectPartition(part,data,reason) {
    write('knowledge/' + part.file.path,data)
    part.count = 1
    part.file.sha256 = sha(data)
    part.file.bytes = Buffer.byteLength(data)
    const altered = JSON.stringify(manifest)
    write('knowledge/manifest.json',altered)
    run(false,'verify','knowledge','--pin',sha(altered))
    const rejected = spawnSync('python3',['-B',resolve(binary,'../ingest.py'),'knowledge',sha(altered),'invalid'],
      {cwd,encoding:'utf8'})
    assert.equal(rejected.status,1,rejected.stderr)
    assert.match(rejected.stderr,reason)
  }
  rejectPartition(manifest.records[0],'"abcdefghij"\n',/Invalid row/)
  rejectPartition(manifest.records[0],rows.split('\n')[0],/Unterminated/)
  write('knowledge/records-0.jsonl',rows)
  manifest.records[0].count = rows.split('\n').length - 1
  manifest.records[0].file.sha256 = sha(rows)
  manifest.records[0].file.bytes = Buffer.byteLength(rows)
  const object = JSON.parse(read('knowledge/files.jsonl').split('\n')[0])
  rejectPartition(manifest.objects,JSON.stringify({...object,path:'../catalog.json'})+'\n',/Invalid object address/)
  const sample = await guide.asset('sample.bin')
  assert.equal(Buffer.from(sample).toString('hex'),'d8ff000055f8')
  assert.equal((await guide.query('optional',{kind:'field',offset:'4'})).total,4)
  assert.match((await guide.lookup('optional#field-4-0')).body,/-12\.3/)
  assert.match((await guide.lookup('optional#example')).body,/Accepted/)
  assert.match((await guide.lookup('required#field-1-1')).body,/Absent.*E_EXCLUDED/)
  assert.match((await guide.lookup('forward#mapping')).body,/Intrinsic/)
  const search = async reader => (await Array.fromAsync(reader.search({text:'TEMPERATURE'}))).map(x=>[x.page.id,x.total])
  const plain = await open({...mount('guide/edition'),run:options.run})
  reads=0
  const expected = await search(plain)
  const cost = reads
  reads=0
  assert.deepEqual(await search(await edition('guide')),expected)
  assert.ok(reads < cost,'A selective query must avoid reading unrelated pages')
  write('demo/sample.bin',Buffer.from('d9ff000055f8','hex'))
  run(false,'check',...args,'--strict','--base','guide','--out','new-input')
  assert.ok(findings('new-input').some(r=>r.ruleId==='revision-impact' &&
    r.properties.passage==='optional#example' && /source bytes/.test(r.message.text)))
  assert.ok(findings('new-input').some(r=>r.ruleId==='stale-evidence' &&
    r.properties.passage==='rules#result' && r.properties.related.includes('optional#example')))
  write('demo/sample.bin',sample)
  write('demo/reading.md',read('demo/reading.md').replace('MUST use','MUST always use'))
  run(true,'build',...args,'--base','guide','--out','changed')
  const impact = findings('changed')
  const changedRule = impact.find(r=>r.ruleId==='revision-impact' && r.properties.related.includes('optional#example'))
  const location = changedRule.locations[0].physicalLocation
  assert.equal(location.region.startLine,3)
  assert.equal(location.artifactLocation.uri,'demo/reading.md')
  cpSync(resolve(cwd,'guide/edition'),resolve(cwd,'standalone'),{recursive:true})
  run(true,'build',...args,'--base','standalone','--out','edition-only')
  assert.deepEqual(findings('edition-only'),impact)
  assert.ok(query('changed','review','--kind','stale-evidence').items.some(r=>r.links.includes('rules#result')))
  run(false,'query','search','--kind','field','--catalog','changed/catalog.json','--cursor',first.cursor)
  const [wrong] = JSON.parse(read('guide/catalog.json'))
  wrong.index = {...JSON.parse(read('changed/catalog.json'))[0].index,path:'changed/index'}
  for (const role of ['review','search','agent']) wrong[role].path='guide/'+role
  wrong.path='guide/edition'
  write('stale-index.json',JSON.stringify([wrong]))
  run(false,'query','explain','R-1','--catalog','stale-index.json')
  assert.ok(impact.some(r=>r.ruleId==='stale-evidence' && r.properties.passage==='rules#result'))
  run(false,'check',...args,'--base','changed','--strict','--out','unchanged')
  assert.deepEqual(findings('unchanged').filter(r=>r.ruleId==='stale-evidence').map(r=>r.properties.state),['persistent'])
  run(false,'check',...args,'--base','changed/edition','--strict','--out','sibling')
  assert.deepEqual(findings('sibling'),findings('unchanged'))
  const recipe = read('demo/format-spec.tsv')
  write('demo/format-spec.tsv',recipe.replace('\tAccepted\t','\tRefused\t'))
  run(true,'build',...args,'--base','changed','--out','observed')
  assert.ok(findings('observed').some(r=>r.ruleId==='revision-impact' && /observed behavior/.test(r.message.text)))
  assert.equal(findings('observed').find(r=>r.ruleId==='stale-evidence').properties.state,'resolved')
  const resolved = findings('observed').find(r=>r.ruleId==='revision-impact' && r.properties.state==='resolved')
  assert.equal(resolved.locations[0].physicalLocation.region.startLine,3)
  assert.equal(resolved.locations[0].physicalLocation.artifactLocation.uri,
    'urn:sha256:'+read('changed/edition/root.sha256')+'#reading.md')
  const history = await edition('observed',{hits:1})
  assert.ok((await Array.fromAsync(history.findings())).some(f=>f.kind==='stale-evidence' && f.state==='resolved'))
  write('demo/format-spec.tsv',recipe.replace('Revision 1','Revision 2'))
  run(false,'check',...args,'--strict','--base','changed','--out','different-reader')
  assert.equal(findings('different-reader').find(r=>r.ruleId==='stale-evidence').properties.state,'persistent')
  write('changed/review/directory','damaged')
  assert.match(run(false,'build',...args,'--base','changed','--out','damaged-base'),/changed part/)
  write('demo/format-spec.tsv',recipe.replace('positive\toptional#example','positive\trules#reader'))
  run(false,'check',...args,'--strict','--out','wrong-type')
  assert.ok(findings('wrong-type').some(r=>r.ruleId==='positive-case'))
  write('demo/format-spec.tsv',recipe)
  write('demo/reading.cbor',sample)
  run(false,'build',...args,'--out','changed-bytes')
  for (const key of ['review','search']) {
    const reader = await edition('guide')
    write('guide/'+key+'/directory','changed')
    await assert.rejects(key==='review' ? reader.findings().next() : search(reader))
  }
  for (const key of ['public/index','notes-site']) {
    write(key + '/directory', 'damaged')
    const broken = await open({ ...options, collections: [mount('notes-site')] })
    await assert.rejects(key === 'notes-site' ? broken.claims('one.md#R-1').next() : broken.exact('R-1'))
  }
  console.log('Verified publication, source selection, comparisons, claims and index integrity')
} finally {
  rmSync(cwd, { recursive: true, force: true })
}
