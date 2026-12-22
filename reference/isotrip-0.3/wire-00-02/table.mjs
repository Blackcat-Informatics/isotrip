// isotrip 0.2 TABLE fixture decoder, independent of the Python column writer.
// Input is one verified, uncompressed 0x33 body. No network or module loading.
import {createHash} from 'node:crypto'

const utf8 = new TextDecoder('utf-8',{fatal:true, ignoreBOM:true})
const MAX_BYTES = 8 << 20, MAX_CELLS = 1 << 18
function need(ok, code='E_TABLE') {
  if (!ok) throw Object.assign(new Error(code),{code})
}
class Reader {
  constructor(buf) { this.buf = buf; this.at = 0 }
  take(n) {
    need(n <= this.buf.length - this.at, 'E_EOF')
    const from = this.at
    this.at += Number(n)
    return this.buf.subarray(from,this.at)
  }
  byte() { return this.take(1)[0] }
  u() {
    let value = 0n
    for (let i=0; i<10; ++i) {
      const b = this.byte()
      need(i<9 || b===1, 'E_VARINT')
      value |= BigInt(b&127) << BigInt(i*7)
      if (b<128) {
        need(!i || b!==0, 'E_VARINT')
        return value
      }
    }
    need(false,'E_VARINT')
  }
  blob() { return this.take(this.u()) }
  text() {
    const bytes = this.blob()
    try { return utf8.decode(bytes) } catch { need(false, 'E_UTF8') }
  }
  done() { need(this.at === this.buf.length, 'E_TRAILING') }
}

function decimal(s,scale) {
  const match = /^([+-]?)([0-9]+)(?:\.([0-9]+))?$/.exec(s)
  need(match && match[0].length===s.length)
  const frac = match[3] ?? ''
  need(!/[1-9]/.test(frac.slice(scale)))
  const digits = (match[2]+frac.slice(0,scale).padEnd(scale,'0')).replace(/^0+/, '') || '0'
  need(digits.length<=19)
  return (match[1]==='-' ? -1n : 1n)*BigInt(digits)
}
function formatted(v,scale,width) {
  let digits = (v<0n ? -v : v).toString().padStart(width+scale,'0')
  if (scale) digits = digits.slice(0,-scale)+'.'+digits.slice(-scale)
  return (v<0n ? '-' : '')+digits
}
function parseColumn(blob,n) {
  const reader = new Reader(blob), mask = reader.take(Math.ceil(n/8))
  if (n%8) need((mask.at(-1) >>> (n%8))===0)
  const kind = reader.byte()
  need(kind<=2)
  if (!kind) {
    const cells = Array.from({length:n}, () => reader.text())
    reader.done()
    return {mask,cells}
  }
  const scale = reader.byte(), width = reader.byte()
  need(scale<=18 && width>0)
  // Keep coefficients in signed 64-bit arithmetic, including ±2^63 boundaries.
  const values = new BigInt64Array(n)
  for (let i=0; i<n; i++) {
    const z = reader.u()
    const value = ((z>>1n) ^ -(z&1n)) + (kind===2 && i ? values[i-1] : 0n)
    need(value===BigInt.asIntN(64,value))
    values[i]=value
  }
  const count = reader.u()
  need(count<=n)
  let previous = -1
  const edits = new Map()
  for (let j=0; j<count; j++) {
    const row = reader.u(), text = reader.text()
    need(row>previous && row<n)
    const i = Number(row)
    need(formatted(values[i],scale,width)!==text && decimal(text,scale)===values[i])
    edits.set(i,text)
    previous=i
  }
  reader.done()
  return {mask,values,edits,scale,width}
}
function cell(column,i) {
  return column.cells ? column.cells[i] :
    (column.edits.get(i) ?? formatted(column.values[i],column.scale,column.width))
}

// Re-read strict CSV independently. An unquoted empty final cell that would
// erase a whole one-field record must fail, even if the source digest agrees.
function checkCsv(source,n,columns) {
  const s = utf8.decode(source)
  need(!s.startsWith('\ufeff'),'E_PROFILE')
  let p=0
  for (let i=0; i<n; i++) {
    need(p<s.length,'E_PROFILE')
    for (let j=0; j<columns.length; ++j) {
      if (j) need(s[p++]===',','E_PROFILE')
      let text
      if (s[p]==='"') {
        const first=++p
        for (;;) {
          p=s.indexOf('"',p)
          need(p>=0,'E_PROFILE')
          if (s[p+1]!=='"') break
          p+=2
        }
        text=s.slice(first,p++).replaceAll('""','"')
      } else {
        const first=p
        while (p<s.length && !',\r\n"'.includes(s[p])) p++
        text=s.slice(first,p)
      }
      need(text===cell(columns[j],i),'E_PROFILE')
    }
    if (p<s.length) {
      if (s[p]==='\r') p++
      need(s[p++]==='\n','E_PROFILE')
    }
  }
  need(p===s.length,'E_PROFILE')
}

export function tableSource(buf) {
  need(buf.length<=MAX_BYTES,'E_LIMIT')
  const r = new Reader(buf), length=r.u(), digest=r.take(32), rows=r.u(), cols=r.u()
  need((rows===0n)===(cols===0n))
  need(length<=MAX_BYTES && rows*cols<=MAX_CELLS,'E_LIMIT')
  const n=Number(rows), m=Number(cols), ends=r.take(n)
  for (let i=0; i<n; ++i) need(ends[i]<=2 && (ends[i]!==0 || i===n-1))
  const parts=Array.from({length:m}, () => r.blob())
  r.done()
  const columns=parts.map(raw=>parseColumn(raw,n))
  const output=Buffer.alloc(Number(length))
  let cursor=0
  function emit(text) {
    const bytes=Buffer.byteLength(text)
    need(bytes<=output.length-cursor,'E_LENGTH')
    cursor+=output.write(text,cursor,bytes,'utf8')
  }
  for (let i=0; i<n; ++i) {
    for (let j=0; j<m; ++j) {
      if (j) emit(',')
      const c=columns[j], text=cell(c,i)
      if ((c.mask[i>>>3]>>>(i&7))&1) {
        emit('"')
        emit(text.replaceAll('"','""'))
        emit('"')
      } else {
        need(!/[",\r\n]/.test(text))
        emit(text)
      }
    }
    if (ends[i]) emit(ends[i]===2 ? '\r\n':'\n')
  }
  need(cursor===output.length,'E_LENGTH')
  need(createHash('sha256').update(output).digest().equals(digest),'E_HASH')
  checkCsv(output,n,columns)
  return output
}
