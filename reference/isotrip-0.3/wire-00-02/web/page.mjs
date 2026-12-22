const el = id => document.getElementById(id)
const samples = document.querySelectorAll('nav button')
let active

async function run(button, file) {
  active?.worker?.terminate()
  const job = active = {}
  const label = file?.name ?? button.dataset.src.split('/').pop()
  const tamper = button.hasAttribute('data-tamper')
  const name = label + (tamper ? ' · changed copy' : '')
  for (const option of samples) option.setAttribute('aria-pressed', String(button === option))
  document.body.dataset.state = 'busy'
  el('state').textContent = 'Checking'
  el('sample').textContent = name
  el('records').replaceChildren()
  el('comparison').hidden = true
  el('progress').value = 0
  el('chain').textContent = ''
  el('summary').textContent = 'Verifying all input bytes.'
  el('output').textContent = 'Waiting for verification'

  function fail(code) {
    if (active !== job) return
    job.worker?.terminate()
    document.body.dataset.state = 'error'
    el('state').textContent = code
    el('output').textContent = 'No output committed.'
    el('summary').textContent = ({
      E_HASH:'The stored and computed digests differ. The decoder rejected the unit.',
      E_COMPARISON:'The two inputs do not produce the same TriG text.',
      E_SUBSET:'This file needs features outside the demo subset.',
      E_LIMIT:'This file exceeds a demo limit.',
      E_RUNTIME:'Check WebAssembly, Web Crypto and module worker support on localhost or HTTPS.',
      E_IO:'Could not load the input. Serve the whole kit from a local static server.'
    })[code] ?? 'The unit could not be decoded.'
  }
  try {
    if (!globalThis.crypto?.subtle) return fail('E_RUNTIME')
    async function load(path,local) {
      if (local && local.size > 65579) return fail('E_LIMIT')
      const source = local ?? await fetch(path, {mode:'same-origin'})
      if (!local && !source.ok) return fail('E_IO')
      const data = new Uint8Array(await source.arrayBuffer())
      if (data.length > 65579) return fail('E_LIMIT')
      return data
    }
    const bytes = await load(button.dataset.src,file)
    if (job !== active || !bytes) return
    let reference
    if (button.dataset.compare) {
      reference = await load(button.dataset.compare)
      if (job !== active || !reference) return
    }
    if (tamper) bytes[bytes.length - 1] ^= 1
    el('sample').textContent = reference ? 'compact.itp  +  s-one.itp' : name + ' · ' + bytes.length + ' bytes'
    el('progress').max = Math.max(1,bytes.length)
    const worker = job.worker = new Worker(new URL('./worker.mjs',import.meta.url), {type:'module'})
    worker.onerror = () => fail('E_RUNTIME')
    worker.onmessage = ({data:{record,result,error}}) => {
      if (job !== active) return
      if (error) return fail(error)
      if (record) {
        const row = document.createElement('div')
        row.className = 'row'
        row.title = record.digest
        for (const text of ['✓ ' + record.name, record.start + '–' + (record.end - 1)]) {
          const span = document.createElement('span')
          span.textContent = text
          row.append(span)
        }
        if (record.widths.length) {
          const note = document.createElement('em')
          note.textContent = 'Vector coding or bit width (G S P O) · ' + record.widths.join('  ')
          row.append(note)
        }
        el('records').append(row)
        el('progress').value = record.end
      } else {
        worker.terminate()
        document.body.dataset.state = 'ok'
        el('state').textContent = reference ? 'Both verified' : result.mode + ' verified'
        if (reference) {
          const base = result.streamBytes, size = result.bytes
          const max = Math.max(base, size)
          el('short').textContent = size + ' B'
          el('long').textContent = base + ' B'
          el('short-bar').style.width = 100 * size / max + '%'
          el('long-bar').style.width = 100 * base / max + '%'
          el('saving').textContent = 'Both files render the same triple. Compact saves ' +
            (base - size) + ' bytes (' + ((base - size) * 100 / base).toFixed(1) +
            '%) on this example by using row IDs and a single digest.'
          el('comparison').hidden = false
        }
        el('summary').textContent = [
          [result.quads,'quad'],[result.names,'named graph'],[result.terms,'term']
        ].map(([n,noun]) => n + ' ' + noun + (n === 1 ? '' : 's')).join('  ·  ')
        el('output').textContent = result.trig || '# Empty dataset'
        el('chain').textContent = result.mode + ' SHA-256  ' + result.final
        if (reference) {
          el('chain').append(document.createElement('br'), 'Stream SHA-256  ' + result.streamDigest)
          const range = document.createElement('div')
          range.className = 'row'
          range.textContent = '✓ STREAM   0–' + (result.streamBytes - 1)
          el('records').append(range)
        }
      }
    }
    const packet = {input:bytes.buffer, reference:reference?.buffer}
    worker.postMessage(packet, reference ? [bytes.buffer,reference.buffer] : [bytes.buffer])
  } catch { fail(job.worker ? 'E_RUNTIME' : 'E_IO') }
}
for (const button of samples) if (button.dataset.src) button.onclick = () => run(button)
el('open').onclick = () => el('file').click()
el('file').onchange = () => {
  const file = el('file').files[0]
  if (file) run(el('open'), file)
  el('file').value = ''
}
run(samples[0])
