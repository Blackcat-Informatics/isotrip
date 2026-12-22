// Node 24+. Tests the exact decoder used by the module worker, without the DOM.
import {strict as assert} from 'node:assert'
import {readFileSync} from 'node:fs'
import {createHash} from 'node:crypto'
import {inspect} from './worker.mjs'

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
