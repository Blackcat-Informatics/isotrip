// Cross-check Python-produced 0.2 specimens, plus in-memory grammar edge cases.
// Run node test-new.mjs with Node 24+. No fixture or network writes.
import { strict as assert } from 'node:assert'
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync } from 'node:fs'
import { decode } from './verify.mjs'

const local = path => new URL(path, import.meta.url)
const read = path => readFileSync(local(path))
const json = path => JSON.parse(read(path))
const files = folder => readdirSync(local(folder)).filter(f => f.endsWith('.itp')).sort()
const hash = data => createHash('sha256').update(data).digest()
const hex = data => hash(data).toString('hex')
const sorted = rows => rows.map(x=>JSON.stringify(x)).sort()
const counts = new Map()
function specimen(file, error, verify) {
  const bytes = read(file)
  try {
    if (error) assert.throws(() => decode(bytes), {code:error})
    else verify(decode(bytes))
  } catch (e) {
    console.error('Failed',file)
    throw e
  }
  const section = file.split('/')[0]
  if (!counts.has(section)) counts.set(section,[0,0])
  ++counts.get(section)[error ? 1 : 0]
}

const manifest=json('compact/manifest.json')
assert.deepEqual(manifest.map(c=>c.file).sort(),files('compact').map(f=>'compact/'+f))
for (const {file,error,expected,bytes,sha256} of manifest) {
  const wire=read(file)
  assert.equal(bytes,wire.length)
  assert.equal(sha256,hex(wire))
  specimen(file,error,value=>{
    for (const key of ['quads','names']) {
      assert.equal(value[key],expected[key])
      assert.deepEqual(sorted(value.logical[key]),sorted(expected.logical[key]))
    }
    assert.deepEqual(value.assets,expected.assets)
  })
}

const media=['application/octet-stream','application/json','text/csv','text/markdown']
function single(value,profile,digest,length,exact) {
  assert.equal(value.quads,0)
  assert.equal(value.names,0)
  assert.deepEqual(value.assets,[digest])
  assert.equal(value.assetRows.length,1)
  const row = value.assetRows[0]
  assert.deepEqual(row.slice(0,3),['1',String(profile),media[profile]])
  const actual=Buffer.from(row[3],'base64')
  assert.equal(actual.length,length)
  assert.equal(hex(actual),digest)
  if (exact) assert.deepEqual(actual,exact)
}
const tables=json('columns/results.json')
for (const file of files('columns')) {
  specimen('columns/'+file,tables.refusals[file],value=>{
    const label=file.replace(/(-stream|-fixed)?\.itp$/,'')
    const expected=tables.cases[label]
    single(value,2,expected.sourceSha256,expected.sourceBytes)
  })
}
const chunks=json('chunks/results.json')
const seattle=read('data/seattle-weather.csv')
const splitSources = [null,
  Buffer.from('{"n":-1.20e+2,"🐈":["a\\\\b","\\u0061",42]}\r\n'),
  Buffer.from('01,"é,🐈","x\r\ny"\r\n02,"y""z",🦊'),
  Buffer.from('# heading · 🐈\r\ncafé\n\nfin')]
for (const file of files('chunks')) {
  const error=chunks.refusals[file.replace(/^bad-|\.itp$/g,'')]
  specimen('chunks/'+file,error,value=>{
    if (file.startsWith('seattle-')) single(value,2,chunks.seattle.sourceHash,seattle.length,seattle)
    else if (file==='cells.itp') single(value,2,chunks.csv.sha256,chunks.csv.bytes)
    else if (file==='text.itp') single(value,3,chunks.text.sha256,chunks.text.bytes)
    else {
      const p=Number(/^split-(\d)\.itp$/.exec(file)[1]), source=splitSources[p]
      single(value,p,hex(source),source.length,source)
    }
  })
}

const pages=json('neighbourhood/results.json')
specimen('neighbourhood/field.itp',null,value=>{
  assert.equal(value.quads,pages.quads)
  assert.equal(value.names,pages.named_graphs)
  assert.equal(hex(sorted(value.logical.quads).join('\n')),pages.quad_set_sha256)
  assert.deepEqual(sorted(value.logical.names),sorted([['I','urn:empty'],['B','9'],['I','urn:audit']]))
  assert.deepEqual(value.assets,[])
})
specimen('neighbourhood/sparse.itp',null,value=>{
  assert.deepEqual(value.logical,{
    names:[['I','urn:empty']],
    quads:[[null,['I','https://example.org/monitor/00000'],['I','urn:kind'],['I','urn:monitor']]]
  })
})
specimen('neighbourhood/misplaced.itp','E_PAGE')
for (const [section,[pos,neg]] of counts) {
  console.log(section, pos+' accepted, '+neg+' expected refusals')
}
const total=[...counts.values()].flat().reduce((a,b)=>a+b,0)
assert.equal(total,91)
console.log(total+'/'+total+' frozen fixtures passed')

const one=read('compact/one.itp')
for (let i=0; i<one.length; i++) assert.throws(()=>decode(one.subarray(0,i)),{code:'E_EOF'})
console.log(one.length+' proper prefixes rejected')

// Small raw records. Recompute every enclosing hash so grammar tests reach the
// target condition. Keys in these synthetic cases all fit in one octet.
const octets=(...xs)=>Buffer.from(xs)
const cat=(...xs)=>Buffer.concat(xs)
const u=n=>n<128 ? octets(n) : cat(octets(128|(n&127)),u(Math.floor(n/128)))
const blob=b=>cat(u(b.length),b)
const str=s=>blob(Buffer.from(s))
const raw=(kind,key,body=octets(),codec=0)=>cat(octets(kind,key,codec),u(body.length),blob(body))
const header=mode=>cat(Buffer.from('ISOT'),octets(0,2,mode,0))
function archive(...records) {
  const h=header(0), end=Buffer.from('IEND')
  const dir=cat(u(records.length),...records.map(r=>cat(r.subarray(0,2),u(r.length),hash(r))))
  const len=Buffer.alloc(8)
  len.writeBigUInt64LE(BigInt(dir.length))
  return cat(h,...records,dir,len,hash(cat(h,dir,len,end)),end)
}
function stream(...records) {
  const h=header(1), out=[h]
  let prev=hash(h)
  for (const r of [...records,raw(0x7f,0)]) {
    prev=hash(cat(prev,r))
    out.push(r,prev)
  }
  return cat(...out)
}
const asset=(key,p,type,data)=>raw(0x30,key,cat(octets(p),str(type),blob(data)))
const admission=json('views/manifest.json').filter(v=>v.profile<4 || v.media!=='application/json')
for (const {file,profile,media:type,error,sha256} of admission) {
  const source=read('views/'+file)
  assert.equal(hex(source),sha256)
  const bytes=archive(asset(1,profile,type,source))
  if (error) assert.throws(()=>decode(bytes),{code:error})
  else assert.deepEqual(decode(bytes).assetRows,[['1',String(profile),type,source.toString('base64')]])
}
console.log(admission.length+' profile admission cases in fresh ASSET records')

const csv=Buffer.from('a\n'), part=raw(0x32,2,csv)
const native=cat(u(csv.length),hash(csv),octets(1,1,1),blob(cat(octets(0,0),str('a'))))
const mapBody=cat(octets(2),str('text/csv'),octets(1,4),hash(cat(csv,csv)),octets(1,2,2,1,2,1))
const map=raw(0x31,2,mapBody), tablePart=raw(0x34,2,native)
const first=asset(1,0,media[0],octets(0xff))
const mixed=[first,map,part,tablePart,raw(0x33,3,native)]
const emptyPage=raw(0x14,1,octets(0,0,0,0,0,0,0))
const expectedRows=[['1','0',media[0],'/w=='],['2','2',media[2],'YQphCg=='],['3','2',media[2],'YQo=']]
let valid=0,refused=0
function reject(wire,code) {
  assert.throws(()=>decode(wire),{code})
  ++refused
}
for (const encode of [stream,archive]) {
  assert.deepEqual(decode(encode(...mixed)).assetRows,expectedRows)
  ++valid
  reject(encode(first,map,part),'E_ORDER')
  reject(encode(first,map,part,raw(0x32,3,csv)),'E_ORDER')
  reject(encode(first,map,part,raw(0x33,2,native)),'E_ORDER')
  reject(encode(first,part),'E_ORDER')
  reject(encode(first,map,part,tablePart,part),'E_ORDER')
  reject(encode(first,raw(0x31,2,mapBody,1)),'E_CODEC')
  reject(encode(first,map,raw(0x32,2,csv,2),tablePart),'E_CODEC')
  reject(encode(first,map,part,raw(0x34,2,native,2)),'E_CODEC')
  const four=cat(octets(4),str('application/json'),octets(0,2),hash(csv),octets(0,1,2,0))
  reject(encode(first,raw(0x31,2,four),part),'E_MAP')
}
assert.deepEqual(decode(archive(emptyPage,...mixed)).assetRows,expectedRows)
++valid
const iri=s=>cat(octets(0),str(s))
const subject=iri('urn:s:0'), blank=octets(1,9), graph=iri('urn:g')
const declaration=raw(0x14,2,cat(octets(1),graph,octets(1,1,0,0,0,0,0)))
const page=s=>raw(0x14,1,cat(octets(3),graph,s,iri('urn:p'),octets(1,1,1,0,1,0,2,0,3,0,2)))
// Repetition on page 2 is legal if the graph has data elsewhere.
assert.deepEqual(decode(archive(page(subject),declaration)).logical.names,[['I','urn:g']])
++valid
reject(archive(emptyPage,declaration),'E_PAGE')
reject(archive(page(blank)),'E_PAGE')
reject(archive(emptyPage,raw(0x11,0,octets(0))),'E_ORDER')
reject(archive(first,emptyPage),'E_ORDER')
reject(archive(raw(0x0f,0,octets(0,0,0)),emptyPage),'E_ORDER')
reject(archive(raw(0x14,1,octets(),2)),'E_CODEC')
reject(archive(raw(0x14,2,octets(0,0,0,0,0,0,0))),'E_ORDER')
reject(stream(emptyPage),'E_ORDER')
console.log('Composed messages', valid+' accepted, '+refused+' expected refusals')
