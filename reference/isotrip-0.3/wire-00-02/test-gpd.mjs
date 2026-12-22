// node test-gpd.mjs — independent checker for the trusted gpd.py typed-view fixtures.
// This checks the decoded tree and schema pin. Source binding belongs to the asset reader.
import {strict as assert} from 'node:assert'
import {readFileSync, statSync} from 'node:fs'
import {createHash} from 'node:crypto'

const PROFILE = 'gpd-2007-v1'
const MAX_BYTES = 1024 * 1024
const MAX_DIGITS = 1024
const hash = source => createHash('sha256').update(source, 'utf8').digest('hex')
function check(ok, code='E_TYPE') {
  if (!ok) throw Object.assign(new Error(code), {code})
}
const schema = ok => check(ok, 'E_SCHEMA')
const limit = ok => check(ok, 'E_LIMIT')
const text = s => typeof s === 'string' && !/[\uD800-\uDFFF]/u.test(s)
const name = s => text(s) && s.length > 0
function parse(raw, code) {
  try { return JSON.parse(raw) }
  catch { check(false, code) }
}
function decimal(s, code='E_TYPE') {
  check(typeof s === 'string', code)
  check(/^(?:0|-?[1-9][0-9]*)$/.test(s), code)
  limit(s.length - (s[0] === '-' ? 1 : 0) <= MAX_DIGITS)
  return BigInt(s)
}
function rational(s) {
  check(/^(?:0|-?[1-9][0-9]*)\/[1-9][0-9]*$/.test(s))
  let [a,b] = s.split('/').map(x => decimal(x))
  if (a < 0n) a = -a
  while (b) [a,b] = [b,a%b]
  check(a === 1n)
}
function utc(s) {
  check(/^(?!0000)[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$/.test(s))
  const instant = new Date(s)
  // Reject impossible dates and 24:00:00, even if the runtime normalizes them.
  check(Number.isFinite(instant.getTime()) && instant.toISOString() === s.slice(0,-1)+'.000Z')
}
function verifyView(raw, expectedPin) {
  limit(raw.length <= MAX_BYTES)
  let json
  try { json = new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(raw) }
  catch { check(false) }
  const envelope = parse(json,'E_TYPE')
  schema(Array.isArray(envelope) && envelope.length === 4)
  const [version,pin,source,tree] = envelope
  schema(version === PROFILE && text(pin) && text(source))
  check(pin === expectedPin && hash(source) === pin, 'E_BIND')
  let work = 250000
  // Compile each declaration once, including branches with no values in this fixture.
  function compile(t, depth=1) {
    limit(depth <= 64 && --work >= 0)
    schema(Array.isArray(t) && name(t[0]))
    const [kind,...args] = t
    const child = x => compile(x, depth+1)
    const atom = test => {
      schema(args.length === 0)
      return x => { check(text(x)); test(x) }
    }
    switch (kind) {
      case 'text': return atom(() => {})
      case 'boolean':
        schema(!args.length)
        return x => check(typeof x === 'boolean')
      case 'integer': return atom(x => decimal(x))
      case 'rational': return atom(rational)
      case 'octets': return atom(x => check(Buffer.from(x,'base64').toString('base64') === x))
      case 'utc': return atom(utc)
      case 'range':
      case 'scaled': {
        schema(args.length === (kind === 'scaled' ? 3 : 2))
        if (kind === 'scaled') {
          const scale = decimal(args.shift(),'E_SCHEMA')
          schema(scale >= 0n && scale <= 38n)
        }
        const [lo,hi] = args.map(s => decimal(s,'E_SCHEMA'))
        schema(lo <= hi)
        return x => {
          const coefficient = decimal(x)
          check(lo <= coefficient && coefficient <= hi)
        }
      }
      case 'enum': {
        const domain = new Set(args)
        schema(args.length > 0 && args.every(name) && domain.size === args.length)
        return x => check(domain.has(x))
      }
      case 'nullable':
      case 'sequence': {
        schema(args.length === 1)
        const visit = child(args[0])
        if (kind === 'nullable') {
          schema(args[0][0] !== 'nullable')
          return x => { if (x !== null) visit(x) }
        }
        return x => {
          check(Array.isArray(x))
          limit((work -= x.length) >= 0)
          for (const y of x) visit(y)
        }
      }
      case 'record':
      case 'choice': {
        const record = kind === 'record'
        const fields = new Map()
        schema(args.length > 0)
        for (const f of args) {
          schema(Array.isArray(f) && f.length === (record ? 3 : 2) && name(f[0]) && !fields.has(f[0]))
          if (record) schema(f[1] === '?' || f[1] === '!')
          fields.set(f[0], {required:f[1] === '!', visit:child(f.at(-1))})
        }
        if (!record) return x => {
          check(Array.isArray(x) && x.length === 2 && fields.has(x[0]))
          fields.get(x[0]).visit(x[1])
        }
        return x => {
          check(Array.isArray(x) && x.length === fields.size)
          limit((work -= x.length) >= 0)
          let i = 0
          for (const {required,visit} of fields.values()) {
            const slot = x[i++]
            check(Array.isArray(slot) && (slot.length === 1 || (!required && slot.length === 0)))
            if (slot.length) visit(slot[0])
          }
        }
      }
      default: schema(false)
    }
  }
  compile(parse(source,'E_SCHEMA'))(tree)
  return tree
}

// Freeze caller pins outside the files under test.
const pins = {
  station:'464a622af2d176fecb18a1a93161f850b21d8a2b7e6b3c8b6f81a4b6119bef67',
  mixed:'d2c8874d8802bc9725d509723b5a44b51481e38d1450367274f90321f5e8df5d',
  spelling:'d2f07d04a312a03e1a70e69d8c5231a17ce0f236192f739cab4bc9a532322dd8'
}
function read(file) {
  const url = new URL('gpd/'+file, import.meta.url)
  limit(statSync(url).size <= MAX_BYTES)
  return readFileSync(url)
}
function fixture(key) {
  const json = key === 'mixed'
  const source = read(key+(json ? '.json' : '.csv'))
  const decl = read(key+'.schema.json')
  const expected = pins[key]
  assert.equal(hash(decl),expected)
  assert.deepEqual(JSON.parse(read(key+'.contract.json')),
    [PROFILE,'1',json ? '1' : '2',hash(source),expected,decl.toString('utf8')])
  return [verifyView(read(key+'.values.json'),expected), source.toString('utf8')]
}
const [station,csv] = fixture('station')
assert.equal(station.length,512)
// This grammar is specific to the known five-column fixture.
const lines = csv.split('\r\n')
assert.equal(lines.pop(),'')
assert.deepEqual(station, lines.map(line => {
  const [,id,time,tenths,rh,site] = /^(\d{4}),([^,]+),(\d+\.\d),(\d+),"([^"]+)"$/.exec(line)
  return [[id],[time],[String(BigInt(tenths.replace('.','')) * 10n)],[rh],[site]]
}))
assert.equal(station[42][0][0],'0011')
const [spelling] = fixture('spelling')
assert.deepEqual(spelling,[[['120'],['0011']],[['120'],['11']],[['0'],['0000']],[['0'],['0']]])
const [mixed,sourceJSON] = fixture('mixed')
assert.deepEqual(mixed,[
  [['9007199254740993'],[true],[],[['bytes','AP8=']]],
  [['18446744073709551615'],[false],[null],[['ratio','-2/3']]],
  [['0'],[true],[''],[['series',['0','-42','999999999999999999999999999']]]]
])
assert.deepEqual(mixed.map(row => row[2]), [[],[null],['']])
const rounded = JSON.parse(sourceJSON)[0].id
const exact = BigInt(mixed[0][0][0])
assert.equal(rounded,9007199254740992)
assert.equal(exact,9007199254740993n)
assert.equal(exact - BigInt(rounded),1n)
assert.equal(BigInt(mixed[1][0][0]),2n ** 64n - 1n)

// These probes mutate the typed representation, independently of the source tests.
const buffer = value => Buffer.from(JSON.stringify(value))
function view(t,x) {
  const s = JSON.stringify(t)
  return [PROFILE,hash(s),s,x]
}
let refusals = 0
function refuse(code,env,expected=env[1]) {
  assert.throws(() => verifyView(buffer(env),expected),{code})
  refusals++
}
const valid = view(['integer'],'4')
refuse('E_BIND',valid,'0'.repeat(64))
refuse('E_BIND',[PROFILE,valid[1],valid[2]+' ',valid[3]])
refuse('E_SCHEMA',['gpd-next',...valid.slice(1)])
for (const decl of [
  ['integer',1], ['integer64'], ['enum','x','x'], ['range','2','1'],
  ['scaled',2,'0','100'], ['scaled','39','0','100'], ['range','-0','1'],
  ['nullable',['nullable',['text']]], ['choice',['ok',['text']],['bad',['unknown']]],
  ['record',['x','?',['text']],['x','!',['text']]]
]) refuse('E_SCHEMA',view(decl,null))
for (const [decl,x] of [
  [['boolean'],'true'], [['text'],'\uD800'], [['text'],false],
  [['integer'],rounded], [['integer'],'-0'], [['integer'],'01'],
  [['range','0','18446744073709551615'],'18446744073709551616'],
  [['scaled','2','-100','100'],'1.00'], [['scaled','2','-100','100'],'-101'],
  [['rational'],'-12/18'], [['rational'],'1/0'], [['rational'],'0/2'],
  [['utc'],'2026-02-29T00:00:00Z'], [['utc'],'2026-01-01T24:00:00Z'],
  [['octets'],'Yf=='], [['enum','X'],'x'], [['nullable',['text']],[]],
  [['choice',['id',['integer']]],['x','1']], [['sequence',['integer']],['1',2]],
  [['record',['a','!',['nullable',['text']]]],[[]]],
  [['record',['a','?',['text']]],[[null]]],
  [['record',['a','?',['text']]],[[1,2]]]
]) refuse('E_TYPE',view(decl,x))
// Limits apply independently to bounds, coefficients and each side of a ratio.
const big = '9'.repeat(1024), tooBig = big+'0'
const scaled = ['scaled','1','-'+big,big]
for (const env of [
  view(['integer'],'-'+big), view(scaled,'-'+big),
  view(['rational'],'-'+big+'/1'+'0'.repeat(1023))
]) assert.equal(verifyView(buffer(env),env[1]),env[3])
refuse('E_LIMIT',view(['integer'],tooBig))
refuse('E_LIMIT',view(['range','-'+tooBig,'1'],'1'))
refuse('E_LIMIT',view(scaled,tooBig))
refuse('E_LIMIT',view(['rational'],tooBig+'/1'))
refuse('E_LIMIT',view(['rational'],'1/'+tooBig))
refuse('E_LIMIT',view(['text'],'x'.repeat(MAX_BYTES)))
refuse('E_LIMIT',view(Array.from({length:64}).reduce(t=>['sequence',t],['text']),[]))
console.log('GPD typed views passed 3 pin checks, 519 records and '+refusals+' expected refusals.')
console.log('First mixed ID as Number = '+rounded+', as BigInt = '+exact+'. Missing, null and empty text remain distinct.')
