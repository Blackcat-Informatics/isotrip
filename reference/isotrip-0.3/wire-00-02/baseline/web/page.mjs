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
  el('progress').value = 0
  el('chain').textContent = ''
  el('summary').textContent = 'Waiting for the complete stream.'
  el('output').textContent = 'Waiting for END'

  function fail(code) {
    if (active !== job) return
    job.worker?.terminate()
    document.body.dataset.state = 'error'
    el('state').textContent = code
    el('output').textContent = 'No output committed.'
    el('summary').textContent = ({
      E_HASH:'The next digest differs from the computed chain. The whole stream was rejected.',
      E_SUBSET:'This file needs features outside the demo subset.',
      E_LIMIT:'This file exceeds a demo limit.',
      E_RUNTIME:'Check WebAssembly, Web Crypto and module worker support on localhost or HTTPS.',
      E_IO:'Could not load the input. Serve the whole kit from a local static server.'
    })[code] ?? 'The stream could not be decoded.'
  }
  try {
    if (!globalThis.crypto?.subtle) return fail('E_RUNTIME')
    if (file && file.size > 65536) return fail('E_LIMIT')
    const source = file ?? await fetch(button.dataset.src, {mode:'same-origin'})
    if (!file && !source.ok) return fail('E_IO')
    const bytes = new Uint8Array(await source.arrayBuffer())
    if (job !== active) return
    if (bytes.length > 65536) return fail('E_LIMIT')
    if (tamper) bytes[bytes.length - 1] ^= 1
    el('sample').textContent = name + ' · ' + bytes.length + ' bytes'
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
          note.textContent = 'Bits per offset (G S P O) · ' + record.widths.join('  ')
          row.append(note)
        }
        el('records').append(row)
        el('progress').value = record.end
      } else {
        worker.terminate()
        document.body.dataset.state = 'ok'
        el('state').textContent = 'Chain verified'
        el('summary').textContent = [
          [result.quads,'quad'],[result.names,'named graph'],[result.terms,'term']
        ].map(([n,noun]) => n + ' ' + noun + (n === 1 ? '' : 's')).join('  ·  ')
        el('output').textContent = result.trig || '# Empty dataset'
        el('chain').textContent = 'Final SHA-256 chain  ' + result.final
      }
    }
    worker.postMessage(bytes.buffer, [bytes.buffer])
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
