// Node 24+. Tests the exact decoder used by the module worker, without the DOM.
import {strict as assert} from 'node:assert'
import {readFileSync} from 'node:fs'
import {createHash} from 'node:crypto'
import {inspect,compareSample} from './worker.mjs'

const load = path => readFileSync(new URL(path, import.meta.url))
const one = load('../vectors/s-one.itp')
const records = []
const result = await inspect(one, r => records.push(r))
assert.equal(result.trig, '<urn:s> <urn:p> "cat" .\n')
assert.equal(result.final, one.subarray(-32).toString('hex'))
assert.deepEqual(records.map(r => r.name), ['RESET','BATCH','END'])
const carry = await inspect(load('../vectors/s-carry.itp'))
assert.equal(carry.trig, result.trig + '<urn:s> {}\n')
assert.equal(carry.batches, 2)
assert.equal((await inspect(load('../vectors/s-empty.itp'))).trig, '')
const weather = await inspect(load('weather.itp'), r => {
  if (r.name === 'BATCH') assert.deepEqual(r.widths,[0,2,0,2])
})
assert.equal(weather.trig, `<urn:weather> {
  <urn:station:01> <urn:sky> "clear" .
  <urn:station:02> <urn:sky> "cloudy" .
  <urn:station:03> <urn:sky> "snow" .
}
`)

// Keep s-one's record layout, replacing only the string with a four-byte scalar.
// All lengths here are single bytes. Recompute both affected chain values.
const sha = (previous, record) => createHash('sha256').update(previous).update(record).digest()
const batch = one.subarray(records[1].start, records[1].end - 32)
const at = batch.indexOf('cat')
const b = Buffer.concat([batch.subarray(0,at-1),Buffer.from([4]),Buffer.from('🐈'),batch.subarray(at+3)])
b[3]++; b[4]++
const digest = sha(Buffer.from(records[0].digest,'hex'),b)
const end = one.subarray(records[2].start,-32)
const cat = Buffer.concat([one.subarray(0,records[1].start),b,digest,end,sha(digest,end)])
assert.equal((await inspect(cat)).trig, '<urn:s> <urn:p> "\\U0001f408" .\n')

const altered = one.slice().map((x,i) => i === one.length - 1 ? x ^ 1 : x)
const seen = []
await assert.rejects(inspect(altered, r => seen.push(r.name)), {code:'E_HASH'})
assert.deepEqual(seen, ['RESET','BATCH'])
await assert.rejects(inspect(load('../vectors/a-one.itp')), {code:'E_SUBSET'})
await assert.rejects(inspect(load('../vectors/bad-after-end.itp')), {code:'E_TRAILING'})
for (let i = 0; i < one.length; ++i) {
  await assert.rejects(inspect(one.subarray(0,i)), e => ['E_EOF','E_END'].includes(e.code))
}
console.log('Web demo decoder passed 5 inputs, 3 expected refusals and 150 truncated prefixes.')

const compact=load('compact.itp')
const comparison=await compareSample(compact,one)
assert.equal(comparison.mode,'Compact')
assert.equal(comparison.trig,result.trig)
assert.equal(comparison.bytes,65)
assert.equal(comparison.streamBytes,150)
assert.equal(comparison.streamDigest,result.final)
assert.equal(comparison.final,compact.subarray(-32).toString('hex'))
function encode(raw) {
  // All positive samples in this test use one-byte payload lengths.
  assert.ok(raw.length<128)
  const head=Buffer.concat([compact.subarray(0,8),Buffer.from([raw.length]),raw])
  return Buffer.concat([head,createHash('sha256').update(head).digest()])
}
assert.equal((await inspect(encode(Buffer.alloc(0)))).trig,'')
const packed=encode(Buffer.concat([Buffer.from([1]),batch.subarray(5)]))
assert.equal((await inspect(packed)).trig,result.trig)
// Repack the same statement with U and gap vectors so mixed-column
// Compact encoders need not choose the same vector forms as this writer.
const mixed=encode(Buffer.concat([Buffer.of(1),compact.subarray(10,-36),Buffer.of(0,0,2,1,0,2,2,3)]))
assert.equal((await inspect(mixed)).trig,result.trig)
const corrupted=Buffer.from(compact)
corrupted[compact.length-1]^=1
await assert.rejects(inspect(corrupted),{code:'E_HASH'})
await assert.rejects(inspect(Buffer.concat([compact,Buffer.of(0)])),{code:'E_TRAILING'})
await assert.rejects(inspect(encode(Buffer.of(2))),{code:'E_SUBSET'})
const invalidId=Buffer.from(compact.subarray(9,-32))
invalidId[invalidId.length-1]=99
await assert.rejects(inspect(encode(invalidId)),{code:'E_REF'})
await assert.rejects(inspect(Buffer.concat([compact.subarray(0,8),Buffer.of(129,128,4)])),{code:'E_LIMIT'})
await assert.rejects(compareSample(compact,altered),{code:'E_HASH'})
await assert.rejects(compareSample(compact,load('weather.itp')),{code:'E_COMPARISON'})
for(let i=0;i<compact.length;i++) {
  await assert.rejects(inspect(compact.subarray(0,i)),{code:'E_EOF'})
}
console.log('Compact passed 4 examples, 7 expected refusals, 65 truncated prefixes and the 65 vs 150 byte comparison.')
