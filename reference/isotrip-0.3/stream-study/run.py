"""Byte and commitment boundaries for the isotrip Stream. Offline, bounded lab."""
from pathlib import Path
import base64
import json
import subprocess
import sys
sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
WIRE = HERE.parent / 'wire-00-02'
sys.path.insert(0, str(WIRE))
import build as w

COUNT = 1024


def encode(batch_size, epoch_size, unit_size):
    """Intern one ID per distinct term per epoch. Do not share state across units."""
    units = []
    for start in range(0, COUNT, unit_size):
        records = []
        for epoch, first in enumerate(range(start, start+unit_size, epoch_size), 1):
            records.append(w.reset(epoch))
            table = {}
            for pos in range(first, first+epoch_size, batch_size):
                terms, rows = [], []

                def intern(term):
                    if term not in table:
                        table[term] = len(table)+1
                        terms.append(term)
                    return table[term]

                for i in range(pos, pos+batch_size):
                    subject = intern(w.iri(f'urn:obs:{i:04d}'))
                    predicate = intern(w.iri('urn:reading'))
                    value = intern(w.integer(i % 101))
                    rows.append([0, subject, predicate, value])
                options = [w.batch(terms, [], rows, codec=c) for c in (0, 1)]
                records.append(min(options, key=lambda x: len(x[2])))
        units.append(w.stream(*records))
    return b''.join(units)


# Independent Node scan of complete sequences and the cut stream. It obtains
# the unit boundaries from records, without receiving the writer's offsets.
NODE = r"""
import {decode} from './verify.mjs'
import {readFileSync} from 'node:fs'
import {strict as assert} from 'node:assert'
import {zstdDecompressSync} from 'node:zlib'
import {createHash} from 'node:crypto'
const sha = (...parts) => {
  const h = createHash('sha256')
  for (const part of parts) h.update(part)
  return h.digest()
}
const header = Buffer.from('49534f5400020100','hex')
const integer = 'http://www.w3.org/2001/XMLSchema#integer'
function inspect(data, batch, epoch, unitSize, cut) {
  let p=0, firstBatch=null, firstCommit=null, units=0, total=0, peak=0, resets=0, batches=0, zstd=0
  function take(n) {
    const a=p
    p+=n
    assert.ok(p<=data.length)
    return data.subarray(a,p)
  }
  function u() {
    let v=0, factor=1
    for (;;) {
      const b=take(1)[0]
      v+=(b&127)*factor
      if (!(b&128)) return v
      factor*=128
    }
  }
  while (p<data.length) {
    const begin=p
    assert.deepEqual(take(8),header)
    let prior=sha(header), active=0
    for (;;) {
      const rec=p, kind=take(1)[0]
      u()
      const codec=take(1)[0], length=u(), stored=take(u())
      const chain=sha(prior,data.subarray(rec,p))
      if (data.length-p<32) {
        assert.ok(cut && kind===127 && data.length-p===31)
        assert.throws(()=>decode(data.subarray(begin)), {code:'E_EOF'})
        assert.equal(units,1024/unitSize-1)
        return {retainedUnits:units,retainedObservations:total,error:'E_EOF'}
      }
      prior=take(32)
      assert.deepEqual(prior,chain)
      if (kind===127) break
      if (kind===32) {
        active=0
        ++resets
      } else {
        assert.equal(kind,33)
        ++batches
        if (codec===1) ++zstd
        const raw=codec===1 ? zstdDecompressSync(stored) : stored
        assert.equal(raw.length,length)
        // The first field of BATCH is the count of newly appended terms.
        let n=0, scale=1
        for (const b of raw) {
          n+=(b&127)*scale
          if (!(b&128)) break
          scale*=128
        }
        active+=n
        peak=Math.max(peak,active)
        if (firstBatch===null) firstBatch=p
      }
    }
    // Validate each complete unit with the existing standalone reader.
    const d=decode(data.subarray(begin,p))
    assert.equal(d.names,0)
    assert.deepEqual(d.assets,[])
    assert.equal(d.quads,unitSize)
    const expected=new Set()
    for (let i=total;i<total+unitSize;i++) {
      const s='urn:obs:'+String(i).padStart(4,'0')
      expected.add(JSON.stringify([null,['I',s],['I','urn:reading'],['L',String(i%101),integer]]))
    }
    for (const q of d.logical.quads) assert.ok(expected.delete(JSON.stringify(q)))
    assert.equal(expected.size,0)
    total+=d.quads
    ++units
    if (firstCommit===null) firstCommit=p
  }
  assert.ok(!cut)
  assert.equal(total,1024)
  assert.equal(batches,1024/batch)
  assert.equal(resets,1024/epoch)
  assert.equal(units,1024/unitSize)
  return {bytes:data.length,units,batches,resets,zstdBatches:zstd,firstBatch,firstCommit,peakActiveTerms:peak}
}
const results=[]
for (const [batch,epoch,unitSize,payload] of JSON.parse(readFileSync(0))) {
  const wire=Buffer.from(payload,'base64')
  const good=inspect(wire,batch,epoch,unitSize,false)
  const truncated=inspect(wire.subarray(0,-1),batch,epoch,unitSize,true)
  results.push({batch,epoch,unitSize,...good,truncated})
}
console.log(JSON.stringify(results))
"""


def run():
    trials = []
    for size in (1, 16, 64, 256, COUNT):
        plans = [(COUNT, COUNT)]
        if size < COUNT:
            plans += [(size, COUNT), (size, size)]
        for epoch, unit in plans:
            wire = encode(size, epoch, unit)
            trials.append([size, epoch, unit, base64.b64encode(wire).decode()])
    rows = json.loads(subprocess.check_output(
        ['node', '--input-type=module', '-e', NODE], cwd=WIRE,
        input=json.dumps(trials).encode()))
    w.save(HERE/'results.json', dict(observations=COUNT, zstd=list(w.z.ZSTD_VERSION),
                                    level=6, truncatedBytes=1, trials=rows))
    for r in rows:
        print(*(r[k] for k in ('batch', 'epoch', 'unitSize', 'units', 'bytes', 'firstBatch',
                                'firstCommit', 'peakActiveTerms')), r['truncated']['retainedObservations'])


if __name__ == '__main__':
    run()
