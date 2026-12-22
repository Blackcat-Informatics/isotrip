// Derive the expected source graph independently, without reading the writer's dictionary.
import {decode} from './verify.mjs'
import {readFileSync} from 'node:fs'
import {createHash} from 'node:crypto'
import {strict as assert} from 'node:assert'

const get = path => readFileSync(new URL(path,import.meta.url))
const sz = JSON.parse(get('sizes.json')).cases
let compared=0
for(const shape of ['repeated','unique']) {
  const spec=sz.find(x=>x.case===shape)
  const expected=new Map()
  let nqBytes=0
  for(let i=0;i<4096;++i) {
    const iri='https://example.org/station/'+String(i).padStart(5,'0')
    for(let j=0;j<4;++j) {
      const p='https://example.org/channel/'+j
      const o=shape==='unique' ? createHash('sha256').update(j+'.'+i).digest('hex').substring(0,32)
                              : String((Math.trunc(i/(3+j))+j)%8)
      expected.set(iri+' '+p,o)
      nqBytes+=Buffer.byteLength('<'+iri+'> <'+p+'> "'+o+'" .\n')
    }
  }
  assert.equal(nqBytes,spec.nq)
  for (const [mode,field] of [['hot','archive_raw'],['cold','archive_zstd6'],['stream','stream_zstd6']]) {
    const bytes=get('vectors/size-'+shape+'-'+mode+'.itp')
    assert.equal(bytes.length,spec[field])
    const result=decode(bytes)
    assert.deepEqual(result.assets,[])
    assert.deepEqual(result.logical.names,[])
    const remain=new Map(expected)
    for(const [g,s,p,o] of result.logical.quads) {
      assert.equal(g,null)
      assert.equal(s[0],'I')
      assert.equal(p[0],'I')
      const key=s[1]+' '+p[1]
      assert.ok(remain.has(key))
      assert.deepEqual(o,['L',remain.get(key),'http://www.w3.org/2001/XMLSchema#string'])
      remain.delete(key)
      compared++
    }
    assert.equal(remain.size,0)
  }
}
console.log(compared+' quad comparisons passed across the six size fixtures')
