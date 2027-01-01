// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import { notices, noticeEntry, noticeText } from './rights.mjs'
import { library } from './host.mjs'

const $ = selector => document.querySelector(selector)
const view = $('#view'), rail = $('#rail'), related = $('#related'), status = $('#status')
let host, task, pin, book, theme
const settings = () => host.catalog.find(item => item.pin === pin).reader ?? {}
// Filtered searches can return only one line of a split comment. Resolve
// candidates against the complete, authenticated source before styling them.
async function passages(reader, entries, signal) {
  const headers = new Map()
  for (const entry of entries) {
    if (!entry.source || headers.has(entry.source) || !['paragraph', 'rationale', 'obligation', 'requirement'].includes(entry.kind)
        || !/<!--|--!?>|SPDX-/.test(entry.body)) continue
    const source = await reader.asset(entry.source, signal)
    headers.set(entry.source, notices(new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(source)))
  }
  return entries.map(entry => {
    const header = headers.get(entry.source)
    const notice = header && noticeEntry(entry, header)
    if (!notice) return entry
    const label = [...notice.tags.map(noticeText), notice.body].filter(Boolean).join(' · ')
    return { ...entry, notice, label: label || 'Document metadata', body: label, boundary: !label }
  })
}
function rights({ name, value }) {
  const line = el('div', null, 'rights')
  line.append(el('strong', name), el('span', value))
  return line
}
const pageKey = id => id.split('#', 1)[0]
const local = id => id.slice(id.indexOf('#') + 1)

function el(name, text, style) {
  const node = document.createElement(name)
  if (text != null) node.textContent = text
  if (style) node.className = style
  return node
}
const eyebrow = text => el('div', text, 'kicker')
const url = (params, edition = pin) => '#' + new URLSearchParams({ edition, ...params })
function link(text, params, style, edition) {
  const a = el('a', text, style)
  a.href = url(params, edition)
  return a
}
function row(text, params, note) {
  const a = link(text, params, 'section')
  if (note) a.append(el('span', note))
  return a
}
function select(name, options, value) {
  const control = el('select')
  control.setAttribute('aria-label', name)
  for (const [key, label] of options) control.add(new Option(label, key))
  control.value = value
  return control
}
function roles() { return [...new Set(book.pages.map(p => p.role))] }
function menu(show) {
  rail.classList.toggle('open', show)
  $('#menu').setAttribute('aria-expanded', String(show))
  if (show) rail.querySelector('a')?.focus()
}
function navigation(key) {
  const list = el('div')
  const modes = el('div', null, 'modes')
  const current = new URLSearchParams(location.hash.slice(1)).get('mode')
  for (const mode of ['Read','Learn','Implement','Inspect','Compare','Review','Research','Atlas']) {
    const a = link(mode, { mode })
    if (current === mode) a.setAttribute('aria-current','page')
    modes.append(a)
  }
  list.append(eyebrow('Workspace'), modes, eyebrow('Library'), link('Overview', { home: 1 }), link('Search & filter', { find: '' }))
  if (host.catalog.find(c => c.pin === pin)?.print) {
    for (const [name, path] of [['Print & editorial report','print.html'],['Edition citation','citation.txt']]) {
      const a = el('a', name)
      a.href = publicationFile(path)
      list.append(a)
    }
  }
  if (theme) {
    const report = el('a', 'Editorial report')
    report.href = theme.report
    list.append(report)
  }
  const resume = localStorage.getItem(pin)
  if (resume) list.append(link('Continue reading →', { id: resume }))
  list.append(el('br'))
  const order = ['Walkthrough', 'Map', 'Overview', 'Normative', 'Profile', 'Comparison', 'Corpus']
  for (const role of new Set([...order, ...roles()])) {
    const pages = book.pages.filter(p => p.role === role)
    if (role === 'Normative') pages.sort((a, b) => a.id.localeCompare(b.id, 'en', { numeric: true }))
    if (!pages.length) continue
    const group = el('details')
    group.append(el('summary', role + ' · ' + pages.length))
    group.open = pages.some(p => p.id === key) || ['Walkthrough', 'Map'].includes(role)
    for (const p of pages) {
      const a = link(p.label, { page: p.id })
      if (key === p.id) a.setAttribute('aria-current', 'page')
      group.append(a)
    }
    list.append(group)
  }
  rail.replaceChildren(list)
}
async function allEntries(page, filter, signal) {
  const entries = []
  for (;;) {
    const part = await book.query(page, { ...filter, skip: entries.length }, signal)
    entries.push(...part.entries)
    if (entries.length === part.total) return { entries, total: entries.length }
    if (!part.entries.length) throw Error('Incomplete page ' + page)
  }
}
function destination(entry, href) {
  if (!href || href.startsWith('/') || /^[a-z][a-z\d+.\-]*:/i.test(href)) return
  const hash = href.indexOf('#')
  const file = hash < 0 ? href : href.slice(0,hash)
  const fragment = hash < 0 ? 'top' : href.slice(hash + 1)
  const path = entry.source.split('/')
  if (file) {
    path.pop()
    for (const part of file.split('/')) {
      if (part === '..') path.pop()
      else if (part && part !== '.') path.push(part)
    }
  }
  const target = path.join('/')
  return entry.links.find(e => (e.relation === 'cites' && e.target === target + '#' + fragment) ||
    (e.relation === 'asset' && e.target === 'assets#' + target))
}

// A reader can inspect or copy a destination without opening it.
function linkDetails(address, external) {
  const dialog = el('dialog', null, 'link-details')
  const title = external ? 'External link' : 'Link destination'
  dialog.setAttribute('aria-label', title)
  const url = el('textarea')
  url.readOnly = true
  url.value = address
  url.setAttribute('aria-label','Destination')
  url.onfocus = () => url.select()
  const actions = el('div', null, 'actions')
  const copy = el('button','Copy link')
  copy.autofocus = true
  const result = el('span')
  result.setAttribute('role','status')
  copy.onclick = async () => {
    try {
      await navigator.clipboard.writeText(address)
      result.textContent = 'Link copied'
    } catch {
      url.focus()
      url.select()
      result.textContent = 'Address selected. Copy it from the text field.'
    }
  }
  actions.append(copy)
  if (external) {
    const open = externalAnchor(address)
    open.textContent = 'Open in new tab'
    actions.append(open)
  }
  const close = el('button','Close')
  close.onclick = () => dialog.close()
  actions.append(close)
  dialog.append(el('h2',title), url, actions, result)
  dialog.onclose = () => dialog.remove()
  document.body.append(dialog)
  dialog.showModal()
}

function externalAnchor(address) {
  const a = el('a')
  a.href = address
  a.target = '_blank'
  a.rel = 'noopener noreferrer'
  a.setAttribute('aria-description','External link, opens in a new tab')
  return a
}

// Resolve only parsed links. No source text is inserted as HTML or loaded as an image.
function attachLink(parent, entry, label, href) {
  const edge = destination(entry, href)
  const external = /^https?:\/\//i.test(href) && URL.canParse(href)
  const name = label.textContent.trim() || href
  if (!label.textContent.trim()) label.append(name)
  if (edge) {
    const a = link(null, { id: edge.target })
    a.append(label)
    parent.append(a)
    return
  }
  if (!href) { parent.append(label); return }
  if (external) {
    const a = externalAnchor(href)
    a.append(label)
    parent.append(a)
  } else parent.append(label)
  const info = el('button',null,'link-info')
  info.dataset.symbol = external ? '↗' : 'ⓘ'
  info.title = (external ? 'External link' : 'Link destination') + ' · ' + href
  info.setAttribute('aria-label','Link options for ' + name)
  info.setAttribute('aria-haspopup','dialog')
  info.onclick = () => linkDetails(href, external)
  parent.append(info)
}

// The specification's math and footnote conventions extend GFM. A citation
// can split the text of an expression across several adjacent runs.
function plainText(node, entry, runs, inLink) {
  const text = runs.map(run => run.text).join('')
  const lead = node.localName === 'p' && !node.hasChildNodes() && !runs[0].target &&
    /^[A-Z][A-Z -]*[A-Z]\.(?=\s+\S)/.exec(text)
  let at = 0, i = 0, start = 0
  function write(parent, from, to) {
    while (start < to && i < runs.length) {
      const run = runs[i]
      const end = start + run.text.length
      if (end > from) {
        const value = run.text.slice(Math.max(0, from - start), to - start)
        parent.append(run.target && !inLink ? link(value,{ id:run.target }) : value)
      }
      if (end > to) break
      start = end
      i++
    }
  }
  if (lead) {
    const label = el('span',null,'run-in')
    at = lead[0].length
    write(label,0,at)
    node.append(label)
  }
  for (const m of text.matchAll(/\$([^$\n]+)\$|\[\^([\w-]+)\]/g)) {
    write(node, at, m.index)
    at = m.index + m[0].length
    if (m[2]) {
      const sup = el('sup')
      sup.append(inLink ? m[2] : link(m[2],{ find:m[0] + ':', source:entry.source, full:1 }))
      node.append(sup)
    } else {
      const span = el('span',null,'math')
      let pos = m.index + 1
      for (const power of m[1].matchAll(/\^\{([^}]+)\}/g)) {
        const mark = m.index + 1 + power.index
        write(span,pos,mark)
        const sup = el('sup')
        pos = mark + power[0].length
        write(sup,mark + 2,pos - 1)
        span.append(sup)
      }
      write(span,pos,at - 1)
      if (!span.querySelector('a')) span.setAttribute('role','math')
      node.append(span)
    }
  }
  write(node,at,text.length)
}

function codeBlock(text) {
  const pre = el('pre')
  pre.tabIndex = 0
  pre.append(el('code',text))
  return pre
}

const containers = new Set(['p','em','del','strong','blockquote','ol','ul','li',
  'h1','h2','h3','h4','h5','h6','table','tr'])

// Consume the balanced events from Blood. Containers never come from source HTML.
function prose(node, entry) {
  if (entry.notice) {
    node.append(...entry.notice.tags.map(rights))
    entry = { ...entry, ...entry.notice }
  }
  const stack = [{ node }]
  const runs = entry.runs
  if (!runs.length && entry.body) {
    node.append(el('p',entry.body))
    return
  }
  let links = 0
  for (let i = 0; i < runs.length; i++) {
    const { style, text, target, value } = runs[i]
    const parent = stack.at(-1).node
    if (!style) {
      const from = i
      while (i+1 < runs.length && !runs[i+1].style) i++
      plainText(parent, entry, runs.slice(from,i+1), links > 0)
    } else if (style === '/') {
      const frame = stack.pop()
      if (frame.href !== undefined) {
        if (--links) stack.at(-1).node.append(frame.node)
        else attachLink(stack.at(-1).node,entry,frame.node,frame.href)
      }
    } else if (style === 'link') {
      links++
      stack.push({ node:document.createDocumentFragment(), href:value })
    } else if (style === 'literal') parent.append(text)
    else if (style === 'code') {
      const code = el('code')
      code.append(target && !links ? link(text,{ id:target }) : text)
      parent.append(code)
    } else if (style === 'pre') parent.append(codeBlock(text))
    else if (style === 'br' || style === 'hr') parent.append(el(style))
    else {
      if (style !== 'cell' && !containers.has(style)) throw Error('Unknown reader event ' + style)
      const header = parent.localName === 'tr' && parent.rowIndex === 0
      const child = el(style === 'cell' ? (header ? 'th' : 'td') : style)
      if (child.localName === 'th') child.scope = 'col'
      if (style === 'ol') child.start = Number(value)
      if (style === 'li' && value) {
        const box = el('input')
        box.type = 'checkbox'
        box.checked = value === 'checked'
        box.disabled = true
        box.setAttribute('aria-label','Task complete')
        child.append(box)
      }
      parent.append(child)
      stack.push({ node:child })
    }
  }
  if (stack.length !== 1) throw Error('Unbalanced reader events')
}

function heading(entry) {
  const fragment = document.createDocumentFragment()
  prose(fragment,entry)
  return fragment.firstElementChild
}

function inspect(e, sections = new Map()) {
  const label = sections.get(e.id)?.textContent ?? (isTableRow(e) ? cells(e).map(cell => cell.textContent.trim()).join(' · ') : e.label)
  related.replaceChildren(eyebrow(e.role + ' / ' + e.kind), el('h2', label))
  const citation = el('details')
  const cite = el('a','Download citation')
  const reference = [book.edition.label, book.edition.id, book.edition.source, 'Revision ' + book.edition.end, pin, e.id].join('\n')
  cite.download = 'citation.txt'
  cite.href = 'data:text/plain;charset=utf-8,' + encodeURIComponent(reference)
  citation.append(el('summary','Cite this passage'), el('small',reference),el('br'),cite)
  const mark = el('button')
  const key = 'bookmark/' + pin + '/' + e.id
  function refresh() {
    const saved = localStorage.getItem(key) !== null
    mark.setAttribute('aria-pressed',String(saved))
    mark.textContent = saved ? 'Remove bookmark' : 'Bookmark passage'
  }
  const feedback = el('span')
  feedback.setAttribute('role','status')
  mark.onclick = () => {
    try {
      if (localStorage.getItem(key) === null) localStorage.setItem(key,e.label)
      else localStorage.removeItem(key)
      refresh()
      feedback.textContent = ''
    } catch {
      feedback.textContent = 'Bookmark change failed. Check browser storage and try again.'
    }
  }
  refresh()
  related.append(mark,feedback,citation, draft(e))
  if (book.annotated) {
    const notes = el('div')
    const enable = el('button', 'Show independent annotations')
    related.append(enable, notes)
    const show = async () => {
      for await (const { collection, assertion, pin: digest } of book.claims(e.id, task.signal)) {
        notes.append(eyebrow(assertion.kind + ' / ' + assertion.label), el('p', assertion.body),
          el('small', [collection.label, collection.body, collection.role, assertion.role, digest].join(' · ')))
      }
    }
    enable.onclick = () => {
      enable.disabled = true
      show().then(() => {
        if (!notes.childElementCount) notes.append(el('p','No annotations on this passage.'))
      }).catch(error => { if (error.name !== 'AbortError') notes.append(el('p',error.message,'tag')) })
    }
  }
  if (e.kind === 'field' || e.kind === 'concept') related.append(el('p', e.body))
  if (e.source) {
    related.append(el('p', 'Bytes [' + e.start + ', ' + e.end + ')', 'position'),
      link(e.source, { id: 'assets#' + e.source }))
  }
  const groups = new Map()
  for (const edge of e.links) {
    if (!groups.has(edge.relation)) groups.set(edge.relation, [])
    groups.get(edge.relation).push(edge.target)
  }
  for (const [rel, targets] of groups) {
    const area = el('div', null, 'links')
    const inverse = rel.startsWith('~')
    area.append(eyebrow((inverse ? '← ' + rel.slice(1) : '→ ' + rel) + ' · ' + targets.length))
    let section = area
    targets.forEach((id, i) => {
      if (i === 6) {
        section = el('details')
        section.append(el('summary', 'Show ' + (targets.length - 6) + ' more'))
        area.append(section)
      }
      const key = pageKey(id)
      const label = sections.get(id)?.textContent ?? (local(id) === 'top' ? book.descriptor(key).label :
        rel === '~governed-by' ? book.descriptor(key).label + ' · ' + local(id) : local(id))
      const a = link(/-[a-f0-9]{16,}$|^[a-f0-9]{64}$/.test(label) ?
        book.descriptor(key).label + ' · ' + label.split('-')[0].replace(/^[a-f0-9]{64}$/,'Reference') : label, { id })
      a.title = id
      if (section !== area) section.append(el('br'))
      section.append(a)
    })
    related.append(area)
  }
}
function publicationFile(path) {
  const item = host.catalog.find(c => c.pin === pin)
  return item.print === true ? path : item.print + '/' + path
}
function home() {
  const edition = book.edition
  view.append(eyebrow((theme?.label ?? 'Specification library') + ' / Revision ' + edition.end), el('h1', edition.label), el('p', edition.body, 'lead'))
  const highlights = el('div',null,'highlights')
  for (const [label, mode, note] of [
    ['Read the specification','Read','Browse the text and follow references.'],
    ['Build a checklist','Implement','Track requirements locally for this revision.'],
    ['Review the evidence','Review','Find unresolved references and discrepancies.']
  ]) highlights.append(row(label, { mode }, note))
  view.append(highlights)
  related.append(eyebrow('Provenance'), el('p', 'Source revision'), el('small', edition.source), el('p', 'Publication SHA-256'), el('small', pin),
    row('License', { id: 'assets#' + edition.role }), row('Source inventory', { page: 'assets' }), row('Coverage', { page: 'coverage' }))
  for (const role of new Set(['Walkthrough', 'Map', 'Overview', 'Normative', ...roles()])) {
    const pages = book.pages.filter(p => p.role === role)
    if (!pages.length) continue
    const group = el('details')
    group.open = ['Walkthrough','Map','Overview','Normative'].includes(role)
    group.append(el('summary', role + ' · ' + pages.length))
    for (const page of pages) group.append(row(page.label, { page: page.id }, page.id))
    view.append(group)
  }
}

async function walkthrough(key, id, signal) {
  const { intro, fields, data, fieldAt } = await book.byteMap(key,signal)
  const requested = new URLSearchParams(location.hash.slice(1)).get('at')
  const refusal = intro.links.find(e=>e.relation === 'first-refusal')
  const selected = id === intro.id && requested != null ? intro :
    id && id !== intro.id ? fields.find(f => f.id === id) : fields.find(f=>f.id === refusal?.target) ?? fields[0] ?? intro
  if (!selected) throw Error('Missing field')
  view.append(eyebrow('Guided reading / ' + data.length + ' bytes'), el('h1', intro.label), el('p', intro.body, 'lead'))
  const board = el('div', null, 'board'), grid = el('div', null, 'hex')
  const bits = el('div', null, 'bits')
  const bitFields = fields.flatMap(field => {
    const edge = field.links.find(e => /^bits-\d+-\d+$/.test(e.relation))
    if (!edge) return []
    const [,start,width] = edge.relation.split('-').map(Number)
    if (Math.floor(start/8) !== Number(field.start) || Math.ceil((start+width)/8) !== Number(field.end)) throw Error('Inconsistent field span')
    return [{ field,start,width }]
  })
  const caption = el('p'), bitCaption = eyebrow('')
  caption.setAttribute('aria-live','polite')
  board.append(eyebrow('Byte offset  /  Hexadecimal'), grid, caption)
  if (bitFields.length) board.append(bitCaption, bits)
  view.append(board)
  const active = el('div')
  view.append(active)
  let cursor = Number(selected.start), currentField = selected
  const ordinals = new Map(fields.map((field,i)=>[field,i]))
  const keys = new Map()
  const bounds = field => field.start === field.end ? 'Empty at offset ' + field.start :
    field.start + '–' + (Number(field.end)-1)
  let visible = [], hovered, focused

  // Previewing a range never changes the cursor, bit selection or URL.
  function preview() {
    const hint = hovered ?? focused
    const field = hint ? hint.field : currentField
    const offset = hint?.offset ?? cursor
    if (field && field !== intro) grid.style.setProperty('--active-range',ordinals.get(field))
    for (const byte of visible) {
      const i = Number(byte.value)
      byte.classList.toggle('mark', !!field && field !== intro && i >= field.start && i < field.end)
    }
    for (const [owner,item] of keys) item.classList.toggle('range-active',owner === field)
    for (const bit of bits.children) {
      bit.classList.toggle('range-active',!!field && bit.dataset.field === field.id)
    }
    if (field && field.start === field.end) {
      caption.textContent = (hint ? 'Preview · ' : '') + field.label + ' · ' + bounds(field)
      return
    }
    const name = field && field !== intro ? field.label + ' · Bytes ' + bounds(field) : 'Unassigned'
    caption.textContent = (hint ? 'Preview ' : 'Offset ') + offset + '   /   0x' + data[offset].toString(16).padStart(2,'0') + '   /   ' + name
  }

  function identify(node, field, offset) {
    const hint = { field, offset }
    if (field && field !== intro) {
      node.style.setProperty('--range',ordinals.get(field))
      node.dataset.field = field.id
    }
    node.onpointerenter = event => {
      if (event.pointerType !== 'touch') { hovered = hint; preview() }
    }
    node.onpointerleave = node.onpointercancel = () => {
      if (hovered === hint) { hovered = null; preview() }
    }
    node.onfocus = () => {
      if (node.matches(':focus-visible')) { focused = hint; preview() }
    }
    node.onblur = () => {
      if (focused === hint) { focused = null; preview() }
    }
  }

  function highlight(field, offset) {
    currentField = field
    cursor = offset
    hovered = focused = null
    const empty = field.start === field.end
    const anchor = Math.min(offset,data.length-1)
    if (!grid.querySelector('button[value="' + anchor + '"]')) windowAt(offset)
    for (const byte of visible) {
      const i = Number(byte.value)
      byte.setAttribute('aria-pressed',String(!empty && i === offset))
      byte.tabIndex = i === anchor ? 0 : -1
    }
    bits.replaceChildren()
    bitCaption.hidden = empty
    if (!empty && bitFields.length) {
      bitCaption.textContent = 'Bits of byte ' + offset + ' · 0x' + data[offset].toString(16).padStart(2,'0')
      for (let i=7; i>=0; i--) {
        const position = offset*8+i
        const owner = bitFields.find(f => position >= f.start && position < f.start+f.width)?.field
        const bit = el('button', String((data[offset] >>> i) & 1))
        bit.title = 'Bit ' + position + ' · ' + (owner?.label ?? 'Unassigned') + ' · ' + bit.textContent
        bit.setAttribute('aria-label',bit.title)
        bit.setAttribute('aria-pressed',String(owner?.id === field.id))
        bit.disabled = !owner
        if (owner) identify(bit,owner,offset)
        bit.onclick = () => {
          highlight(owner,offset)
          history.replaceState(null,'',url({id:owner.id,at:offset}))
          bits.children[7-i].focus()
        }
        bits.append(bit)
      }
    }
    active.replaceChildren(eyebrow('Bytes [' + field.start + ', ' + field.end + ')'), el('h2', field.label), el('p', field.body, 'lead'))
    identify(active.firstElementChild,field,offset)
    for (const other of fields) {
      if (!empty && other.id !== field.id && offset >= other.start && offset < other.end) {
        const item = row('Also covers byte '+offset+' · '+other.label, {id:other.id, at:offset},
          'Bytes ['+other.start+', '+other.end+')')
        identify(item,other,offset)
        active.append(item)
      }
    }
    inspect(field)
    identify(related.querySelector('.position'),field,offset)
    preview()
  }
  function choose(offset) {
    const field = fieldAt(offset) ?? intro
    highlight(field,offset)
    history.replaceState(null, '', url({ id:field.id, at:offset }))
  }
  let width
  function fit() {
    const columns = grid.clientWidth >= 520 ? 16 : grid.clientWidth >= 300 ? 8 : 4
    if (columns === width) return
    width = columns
    grid.style.setProperty('--width', width)
    if (grid.childElementCount) {
      const focused = grid.contains(document.activeElement)
      windowAt(cursor)
      highlight(currentField, cursor)
      if (focused) grid.querySelector('[tabindex="0"]')?.focus()
    }
  }
  fit()
  window.addEventListener('resize', fit, {signal})
  function windowAt(at) {
    grid.replaceChildren()
    visible = []
    const start = Math.max(0, Math.floor(at / width) - 12) * width
    for (let i = start; i < Math.min(data.length, start + 48 * width); i++) {
      const field = fieldAt(i)
      if (i % width === 0) grid.append(el('small', String(i).padStart(4,'0')))
      const b = el('button',data[i].toString(16).padStart(2,'0'))
      b.value = i
      b.title = 'Byte ' + i + ' · ' + b.textContent + (field ? ' · ' + field.label + ' · ' + bounds(field) : '')
      b.setAttribute('aria-label',b.title)
      identify(b,field,i)
      b.onclick = () => choose(i)
      visible.push(b)
      grid.append(b)
    }
  }
  const jump = el('input')
  jump.type = 'number'
  jump.min = 0
  jump.max = data.length - 1
  jump.disabled = !data.length
  jump.setAttribute('aria-label','Go to byte')
  jump.placeholder = 'Go to byte'
  jump.onchange = () => {
    if (jump.value && jump.reportValidity()) choose(jump.valueAsNumber)
  }
  board.prepend(jump)
  grid.onkeydown = e => {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -width, ArrowDown: width }[e.key]
    if (!step) return
    e.preventDefault()
    const next = Number(e.target.value) + step
    if (next < 0 || next >= data.length) return
    if (!grid.querySelector('button[value="' + next + '"]')) windowAt(next)
    const button = grid.querySelector('button[value="' + next + '"]')
    if (button) { button.focus(); button.click() }
  }
  const offset = Number(requested ?? cursor)
  highlight(selected, Number.isInteger(offset) && offset >= selected.start && offset < selected.end ? offset : cursor)
  const anchor = grid.querySelector('[tabindex="0"]')
  if (anchor) grid.scrollTop = anchor.offsetTop - grid.offsetTop - grid.clientHeight / 2
  const actions = el('div', null, 'actions')
  for (const edge of intro.links.filter(e => e.relation !== 'source' && !e.relation.endsWith('example'))) {
    const label = {'first-refusal':'First refusal',case:'Expected result','explained-by':'Explanation',counterpart:'Compare counterpart',definition:'Definition',observation:'Observation','~positive':'Positive case','~negative':'Refusal case'}[edge.relation]
    actions.append(link(label || edge.relation + ' · ' + local(edge.target), { id: edge.target }))
  }
  view.append(actions, el('h2', 'Fields'))
  const legend = el('div',null,'field-key')
  for (const f of fields) {
    const item = row(bounds(f) + '   ' + f.label, { id:f.id })
    identify(item,f,Number(f.start))
    keys.set(f,item)
    legend.append(item)
  }
  view.append(legend)
  preview()
}

async function diagram(page, id, signal) {
  const { entries } = await allEntries(page.id, {}, signal)
  const focus = id ? entries.find(entry => entry.id === id) : entries[0]
  if (!focus) throw Error("Missing concept")
  const concepts = el("nav", null, "map")
  concepts.setAttribute("aria-label", "Concepts")
  const byId = new Map(entries.map(entry => [entry.id, entry]))
  for (const item of entries) {
    const tab = link(item.label, { id: item.id }, item === focus ? "active" : "")
    if (item === focus) tab.setAttribute("aria-current", "true")
    concepts.append(tab)
  }
  view.append(eyebrow("Concept map"), el("h1", page.label), concepts,
    el("h2", focus.label), el("p", focus.body, "lead"))
  for (const [kind,title] of [['field','Layout'],['column','Columns'],['state','Transitions'],['production','Grammar']]) {
    const members = entries.filter(e=>e.kind===kind)
    if (!members.length) continue
    const figure = el('figure',null,'flow')
    figure.append(el('figcaption',title))
    for (const member of members) {
      const group = el('div')
      group.append(link(member.label,{id:member.id},'tag'))
      for (const edge of member.links) {
        const other = byId.get(edge.target)
        if (edge.relation.startsWith('~') || other?.kind !== kind) continue
        group.append(el('small',' → ' + edge.relation + ' → '),link(other.label,{id:other.id},'tag'))
      }
      group.append(el('p',member.body))
      figure.append(group)
    }
    view.append(figure)
  }
  const relationships = el("ul", null, "relationships")
  for (const edge of focus.links) {
    const target = byId.get(edge.target)
    if (!target) continue
    const item = el("li")
    if (edge.relation.startsWith("~")) {
      item.append(link(target.label, { id: target.id }), " → " + edge.relation.slice(1) + " → " + focus.label)
    } else {
      item.append(focus.label + " → " + edge.relation + " → ", link(target.label, { id: target.id }))
    }
    relationships.append(item)
  }
  if (relationships.childElementCount) view.append(relationships)
  for (const edge of focus.links.filter(l => l.relation === 'defined-by')) {
    const [rule] = await passages(book, [await book.lookup(edge.target, signal)], signal)
    view.append(row(rule.label, { id: rule.id }, rule.body))
  }
  inspect(focus)
}
async function comparison(page, id, params, signal) {
  const first = await book.query(page.id, { take: 2 }, signal)
  const [top] = first.entries
  view.append(eyebrow('Comparison'), el('h1', page.label))
  if (top.kind === 'profile') {
    const pair = el('div', null, 'pair')
    for (const side of first.entries) {
      const column = el('div')
      const doc = side.links.find(l => l.relation === 'defines').target
      column.append(link(side.label, { id: doc }), el('p', side.body))
      const checks = await allEntries(pageKey(doc), { kind: 'check' }, signal)
      for (const check of checks.entries) column.append(row(check.label, { id: check.id }, check.body))
      pair.append(column)
    }
    view.append(pair)
    related.append(eyebrow('Scope'), el('p', 'Check numbers belong to each profile. Matching numbers alone do not establish a shared rule.'))
    return
  }
  const other = await host.edition(top.body, signal)
  const same = other.edition.id === book.edition.id
  const kinds = same ? ['changed', 'added', 'removed', 'unchanged'] : ['similar', 'different', 'unknown']
  const kind = params.get('kind') ?? (same ? 'changed' : '')
  const actions = el('div', null, 'actions')
  for (const k of kinds) actions.append(link(k, { page: page.id, kind: k }, kind === k ? 'tag' : ''))
  view.append(actions)
  const skip = Number(params.get('skip') || 0)
  const result = await book.query(page.id, { kind, skip, take: 30 }, signal)
  const selected = id && id !== top.id ? await book.lookup(id, signal) : result.entries.find(e => e.kind !== 'edition')
  if (selected) {
    const pair = el('div', null, 'pair')
    const current = selected.links.find(l => l.relation === 'current')?.target
    view.append(el('h2', selected.label), eyebrow(selected.kind))
    if (!same) view.append(el('p', selected.body))
    for (const [reader, target, digest] of [[book, current, pin], [other, selected.kind === 'added' ? null : local(selected.id), top.body]]) {
      const column = el('div')
      column.append(eyebrow(reader.edition.label))
      if (target) {
        const [entry] = await passages(reader, [await reader.lookup(target, signal)], signal)
        const paragraph = el('div', null, 'lead')
        if (digest === pin) prose(paragraph, entry)
        else paragraph.append(entry.body)
        column.append(link(entry.label, { id: target }, null, digest), paragraph)
      } else column.append(el('p', 'No rule under this identifier.'))
      pair.append(column)
    }
    view.append(pair)
    inspect(selected)
  }
  view.append(el('h2', 'Correspondences'))
  for (const entry of result.entries.filter(e => e.kind !== 'edition')) view.append(row(entry.label, { id: entry.id, kind, skip }, entry.kind))
  pager(result.total, skip, 30, { page: page.id, kind })
}
function pager(total, skip, take, params) {
  const actions = el('div', null, 'actions')
  if (skip) actions.append(link('← Previous', { ...params, skip: Math.max(0, skip - take) }))
  actions.append(el('small', total ? (skip + 1) + '–' + Math.min(total, skip + take) + ' of ' + total : 'No results'))
  if (skip + take < total) actions.append(link('Next →', { ...params, skip: skip + take }))
  view.append(actions)
}
function isTableRow(entry) {
  return entry.parent && ['row','assignment','observation','check'].includes(entry.kind) && entry.body.startsWith('|')
}
function cells(entry) {
  const row = el('tr')
  prose(row,entry)
  return Array.from(row.cells)
}

function tableRow(table, entry, number, selected) {
  const heading = number === 0
  const parts = cells(entry)
  const labels = parts.map(cell => cell.textContent.trim())
  if (number === 1 && labels.every(part=>/^:?-+:?$/.test(part))) return
  const group = heading ? table.createTHead() : table.tBodies[0] || table.createTBody()
  const tr = group.insertRow()
  if (selected) tr.className = 'selected'
  for (const [i,part] of parts.entries()) {
    const cell = heading ? el('th') : part
    if (heading) {
      cell.scope = 'col'
      cell.append(...part.childNodes)
    }
    if (i === 0) {
      const ref = link('§',{id:entry.id},'row-link')
      ref.setAttribute('aria-label','Open row ' + labels.join(' '))
      cell.prepend(ref)
    }
    tr.append(cell)
  }
}

function permalink(entry) {
  const ref = link('§', { id: entry.id }, 'permalink')
  ref.title = 'Open ' + entry.kind + (entry.source ? ' at byte ' + entry.start : ' ' + entry.label)
  ref.setAttribute('aria-label', ref.title)
  return ref
}

function passageBlock(entry, selected, section) {
  const block = el('article', null, entry === selected ? 'selected' : '')
  if (section) block.append(section)
  else if (['grammar','diagram'].includes(entry.kind)) {
    if (entry.runs[0]?.style === 'pre') prose(block,entry)
    else block.append(codeBlock(entry.body))
  } else if (entry.source && ['row','assignment','observation','check'].includes(entry.kind)) {
    block.append(el('div', entry.body, 'raw'))
  } else {
    if (!entry.source && !/^h[1-6]$/.test(entry.runs[0]?.style)) {
      block.append(el('h2',entry.label))
    }
    if (entry.kind === 'requirement') block.classList.add('requirement')
    prose(block, entry)
  }
  block.prepend(permalink(entry))
  return block
}

// Consecutive citations can belong to a single list. Nested lists already
// belong to their parent item in the parsed passage.
function appendPassage(content, entry, selected) {
  const block = passageBlock(entry, selected)
  const list = block.lastElementChild
  if (block.childElementCount !== 2 || !list.matches('ol,ul')) {
    content.append(block)
    return
  }
  const first = list.firstElementChild
  first.prepend(block.firstElementChild)
  if (entry === selected) first.classList.add('selected')
  const previous = content.lastElementChild
  if (previous?.localName === list.localName) previous.append(...list.children)
  else content.append(list)
}

async function enclosingSection(entry, entries, sections, signal) {
  const visited = new Set()
  while (!sections.has(entry.id) && entry.parent) {
    if (visited.has(entry.id)) throw Error('Circular containment at ' + entry.id)
    visited.add(entry.id)
    entry = entries.find(e => e.id === entry.parent) ?? await book.lookup(entry.parent,signal)
  }
  return entry.id
}

async function browse(page, id, params, signal) {
  const take = 36
  let skip = Number(params.get('skip') || 0)
  if (id) {
    const at = await book.query(page.id, { id, take: 1 }, signal)
    if (!at.total) throw Error('Unknown entry')
    skip = Math.floor(at.position / take) * take
  }
  const result = await book.query(page.id, { skip, take }, signal)
  const entries = await passages(book, result.entries, signal)
  const selected = entries.find(e => e.id === id) ?? entries[0]
  if (!selected) throw Error('No entries at this position')
  const doc = !['Assets','Evidence','Corpus'].includes(page.role)
  const content = doc ? el('div', null, 'reading') : view
  if (doc) view.append(content)
  const headings = doc ? (await allEntries(page.id, { outline:true }, signal)).entries : []
  const sections = new Map(headings.map(section => [section.id, heading(section)]))
  const title = entries.find(e => e.id === headings[0]?.id && e.label === page.label && sections.get(e.id).localName === 'h1')
  content.append(eyebrow(page.role + ' / ' + page.id))
  if (title) content.append(passageBlock(title, selected, sections.get(title.id)))
  else content.append(el('h1', headings[0]?.label === page.label ? sections.get(headings[0].id).textContent : page.label))
  inspect(selected, sections)
  if (selected.kind === 'case') {
    const target = selected.links.find(e => e.relation === 'expectation')
    if (target) {
      const data = await book.asset(local(target.target), signal)
      content.append(eyebrow('Expected values'), el('pre', new TextDecoder('utf-8', { fatal: true }).decode(data)))
    }
  }
  if (doc) {
    localStorage.setItem(pin, selected.id)
    if (sections.size) {
      const contents = el('details', null, 'contents')
      contents.append(el('summary', 'In this document'))
      const active = await enclosingSection(selected, entries, sections, signal)
      const items = el('div',null,'section-list')
      for (const [id,node] of sections) {
        const item = row(node.textContent, { id })
        item.style.setProperty('--level',node.localName.slice(1))
        if (id === active) item.setAttribute('aria-current','location')
        items.append(item)
      }
      contents.append(items)
      const outline = contents.cloneNode(true)
      outline.open = true
      rail.querySelector('.modes').after(outline)
      const current = outline.querySelector('[aria-current=location]')
      if (current) {
        const list = current.parentElement
        list.scrollTop = current.offsetTop - (list.clientHeight - current.offsetHeight) / 2
      }
      content.append(contents)
    }
  }
  if (selected.kind === 'asset') {
    const download = el('button', 'Open verified source')
    download.onclick = async () => {
      try {
        const bytes = await book.asset(selected.label, signal)
        const a = el('a', 'Download original')
        a.href = URL.createObjectURL(new Blob([bytes], { type: 'application/octet-stream' }))
        a.download = selected.label.split('/').at(-1)
        signal.addEventListener('abort', () => URL.revokeObjectURL(a.href), { once: true })
        const raw = el('pre')
        try { if (bytes.length > 1048576) throw RangeError()
          const { tags, body } = notices(new TextDecoder('utf-8', { fatal: true }).decode(bytes))
          raw.append(...tags.map(rights), body) }
        catch { raw.textContent = Array.from(bytes.slice(0, 4096), b => b.toString(16).padStart(2, '0')).join(' ') }
        download.replaceWith(a, raw)
      } catch (error) { showError(error) }
    }
    view.append(el('h2', selected.label), el('small', selected.end + ' bytes · SHA-256 ' + selected.body), el('br'), download)
  } else if (!doc) {
    view.append(el('h2', selected.label), el('pre', selected.body))
  }
  let table, group, headerPosition
  for (const [index, entry] of entries.entries()) {
    if (!doc) {
      const a = row(entry.label, { id: entry.id }, ['count','measure'].includes(entry.kind) ? entry.body : entry.kind)
      if (entry === selected) a.classList.add('selected')
      view.append(a)
      continue
    }
    if (entry === title || entry.boundary) continue
    if (sections.has(entry.id)) {
      content.append(passageBlock(entry, selected, sections.get(entry.id)))
      continue
    }
    if (entry.kind === 'document') continue
    if (entry.kind === 'table') {
      group = entry
      headerPosition = skip + index + 1
      table = null
      continue
    }
    if (isTableRow(entry)) {
      if (group?.id !== entry.parent) {
        const parent = await book.query(page.id, {id:entry.parent,take:1}, signal)
        group = parent.entries[0]
        if (group?.kind !== 'table') throw Error('Missing table for ' + entry.id)
        headerPosition = parent.position + 1
        table = null
      }
      const number = skip + index - headerPosition
      if (!table) {
        const frame = el('div', null, 'table-frame')
        frame.tabIndex = 0
        frame.setAttribute('role','region')
        frame.setAttribute('aria-label','Table in ' + page.label)
        table = el('table')
        frame.append(table)
        content.append(frame)
        if (number > 0) {
          const header = await book.query(page.id, { skip: headerPosition, take: 1 }, signal)
          tableRow(table,header.entries[0],0,false)
        }
      }
      tableRow(table,entry,number,entry === selected || group === selected)
      continue
    }
    appendPassage(content, entry, selected)
  }
  pager(result.total, skip, take, { page: page.id })
  if (id && doc) view.querySelector('.selected')?.scrollIntoView({ block: 'start' })
}
async function search(params, signal) {
  const text = params.get('find')
  const fieldsToMatch = ['source', 'offset', 'relation', 'target']
  if (book.indexed && text && !['full', 'role', 'kind', ...fieldsToMatch].some(name => params.has(name))) {
    const skip = Number(params.get('skip') || 0)
    const { entries, total } = await book.exact(text, { signal, skip, take: 30 })
    if (total) {
      view.append(eyebrow('Exact identifier'),el('h1',text),el('p', entries.length + ' of ' + total))
      for (const e of entries) view.append(row(e.label, { id: e.body }, e.role + ' · ' + e.body))
      pager(total, skip, 30, { find: text })
      view.append(link('Search full text instead', { find: text, full: 1 }))
      return
    }
  }
  const scope = params.get('role') || ''
  const kind = params.get('kind') || ''
  const counts = await allEntries('coverage', {  }, signal)
  const roleChoice = select('Collection', [['','All collections'], ...roles().map(r => [r,r])], scope)
  const kindChoice = select('Object type', [['','All types'], ...counts.entries.filter(e => e.kind === 'count').map(e => [e.label, e.label + ' · ' + e.body])], kind)
  const filters = el('div', null, 'filters')
  filters.append(roleChoice, kindChoice)
  const compound = {}
  const fields = {}
  for (const name of fieldsToMatch) {
    const field = fields[name] = el("input")
    field.placeholder = name
    field.setAttribute("aria-label",name)
    field.value = params.get(name) || ""
    if (field.value) compound[name] = field.value
    filters.append(field)
  }
  const apply = el("button","Apply filters")
  const save = el('button','Save this search')
  save.onclick = () => {
    const key = 'filters/' + pin
    const saved = JSON.parse(localStorage.getItem(key) || '[]')
    localStorage.setItem(key,JSON.stringify([...new Set([...saved,params.toString()])]))
    save.textContent = 'Saved in Research'
  }
  filters.append(apply,save)
  apply.onclick = roleChoice.onchange = kindChoice.onchange = () => {
    const query = { find: text, role: roleChoice.value, kind: kindChoice.value }
    for (const [name,field] of Object.entries(fields)) if (field.value) query[name] = field.value
    location.hash = url(query)
  }
  view.append(eyebrow(book.edition.label), el('h1', text ? '“' + text + '”' : 'Search & filter'), filters)
  related.append(eyebrow('Search'), el('p', 'Search labels, identifiers and full text. Choose a collection to narrow the results.'))
  if (!kind && !scope && !text && !Object.keys(compound).length) { $('#text').focus(); return }
  status.textContent = 'Searching…'
  const found = el('p')
  view.append(found)
  let total = 0
  for await (const group of book.search({ text, kind, ...compound, take: 6 }, { role: scope, signal })) {
    signal.throwIfAborted()
    total += group.total
    found.textContent = total + ' results'
    const section = el('details')
    section.open = total - group.total < 24
    section.append(el('summary', group.page.label + ' · ' + group.total))
    async function append(items) {
      for (const entry of await passages(book, items, signal)) {
        section.append(row(entry.label, { id: entry.id },
          entry.notice ? 'Document metadata' : entry.kind))
        if (entry.notice) continue
        const note = section.lastChild.lastChild
        const index = text ? entry.body.toLowerCase().indexOf(text.toLowerCase()) : -1
        if (index < 0) note.append(' · ' + entry.body.slice(0,100))
        else note.append(index > 55 ? ' · …' : ' · ',entry.body.slice(Math.max(0,index-55),index),
          el('mark',entry.body.slice(index,index+text.length)),entry.body.slice(index+text.length,index+text.length+70))
      }
    }
    await append(group.entries)
    if (group.total > group.entries.length) {
      let skip = group.entries.length
      const more = el('button', 'More matches')
      more.onclick = async () => {
        more.disabled = true
        try {
          const next = await book.query(group.page.id, { kind, text, ...compound, skip, take: 30 }, signal)
          await append(next.entries)
          skip += next.entries.length
          more.remove()
          if (skip < group.total) section.append(more)
        } catch (error) { showError(error) }
        more.disabled = false
      }
      section.append(more)
    }
    view.append(section)
  }
  found.textContent = total + ' results'
}
async function checklist(params, signal) {
  const role = (params.get('actor') || '').toLowerCase()
  const declared = new Map()
  const rolesPresent = await book.query('coverage',{text:'role',kind:'count'},signal)
  if (rolesPresent.entries.some(e=>e.label==='role')) for await (const batch of book.search({ kind:'role' }, {signal})) {
    const roles = await allEntries(batch.page.id,{kind:'role'},signal)
    for (const role of roles.entries) declared.set(role.id,role.label)
  }
  const choices = new Map([['','All passages'],['reader','Reader'],['writer','Writer'],['decoder','Decoder'],['encoder','Encoder']])
  for (const label of declared.values()) {
    const value = label.toLowerCase()
    if (!choices.has(value)) choices.set(value,label)
  }
  const actor = select('Role', [...choices], role)
  const profile = select('Profile', [['','All profiles'], ...book.pages.filter(p => p.role === 'Profile').map(p => [p.id,p.label])], params.get('profile') || '')
  profile.onchange = actor.onchange = () => { location.hash = url({ mode: 'Implement', actor: actor.value, profile: profile.value }) }
  const progress = el('p')
  progress.setAttribute('role','status')
  view.append(actor, profile, progress, el('p','Declared roles take precedence over words in the passage. Checkmarks are personal notes.'))
  const items = []
  function count() {
    progress.textContent = items.filter(item => item.checked).length + ' of ' + items.length + ' passages reviewed'
  }
  for (const page of book.pages.filter(p => p.role === 'Normative' || (p.role === 'Profile' && (!profile.value || p.id === profile.value)))) {
    let skip = 0
    for (;;) {
      const part = await book.query(page.id, { skip, take: 100 }, signal)
      for (const e of await passages(book, part.entries, signal)) {
        if (!['requirement','obligation','check'].includes(e.kind) && !/\b(MUST|MAY|SHALL|SHOULD|REQUIRED|RECOMMENDED|OPTIONAL)\b/.test(e.body)) continue
        if (['grammar','diagram','table','document'].includes(e.kind)) continue
        const actors = e.links.filter(l=>l.relation === '~defines' && declared.has(l.target)).map(l=>declared.get(l.target))
        if (role && !(actors.length ? actors.some(name=>name.toLowerCase() === role) : e.body.toLowerCase().includes(role))) continue
        const profiles = e.links.filter(l=>l.relation === 'applies-to')
        if (profile.value && profiles.length && !profiles.some(l=>pageKey(l.target) === profile.value)) continue
        const key = 'read/' + pin + '/' + e.id
        const input = el('input')
        input.type = 'checkbox'
        input.setAttribute('aria-label','Reviewed ' + e.id)
        input.checked = localStorage.getItem(key) === '1'
        input.onchange = () => { localStorage.setItem(key,input.checked ? '1' : '0'); count() }
        items.push(input)
        const block = el('div',null,'checkrow')
        const entry = el('div')
        const text = el('div')
        prose(text, e)
        entry.append(link(e.id, { id: e.id }), text)
        block.append(input,entry)
        view.append(block)
      }
      skip += part.entries.length
      if (skip >= part.total) break
    }
  }
  count()
}

async function editorial(params, signal) {
  const findings = []
  for await (const finding of book.findings(signal)) findings.push(finding)
  const controls = el('div', null, 'filters')
  const panel = el('section')
  panel.append(el('h2', 'Editorial findings'))
  let filtered = findings
  const query = Object.fromEntries(params)
  for (const [name, key] of [['Severity','label'], ['Document','source'], ['Rule','kind'], ['Implementation role','role'], ['Revision status','state']]) {
    const options = new Set(findings.map(f => f[key]).filter(Boolean))
    const field = select(name, [['',name], ...[...options].sort().map(value => [value,value])], query[key] || '')
    field.onchange = () => { location.hash = url({ ...query, [key]: field.value, skip: 0 }) }
    controls.append(field)
    if (field.value) filtered = filtered.filter(item => item[key] === field.value)
  }
  const skip = Number(params.get('skip') || 0)
  panel.append(controls, el('p', filtered.length + ' of ' + findings.length + ' findings'))
  for (const f of filtered.slice(skip, skip + 25)) {
    const box = el('article', null, 'finding ' + f.label)
    const old = f.state === 'resolved'
    const digest = old ? f.base : pin
    const mounted = host.catalog.some(item => item.pin === digest)
    box.append(eyebrow([f.label,f.kind,f.state,f.role].filter(Boolean).join(' · ')),el('p', f.body))
    if (old) box.append(el('small','Earlier edition · ' + digest))
    const source = f.source ? f.source + ' · line ' + f.line + ' · bytes [' + f.start + ', ' + f.end + ')' : 'Whole edition'
    if (!f.target) box.append(el('small',source))
    for (const edge of f.links) {
      const label = edge.relation === 'passage' ? source : 'Recheck · ' + edge.target
      box.append(mounted ? link(label,{id:edge.target},'section',digest) : el('small',label + ' · ' + edge.target))
    }
    if (mounted && f.source) box.append(link('View original source',{id:'assets#'+f.source},null,digest))
    panel.append(box)
  }
  view.append(panel)
  if (filtered.length > 25) pager(filtered.length, skip, 25, query)
}

function localNotes() {
  const prefix = 'draft/' + pin + '/'
  const notes = Object.keys(localStorage).filter(k=>k.startsWith(prefix)).sort()
    .map(key=>JSON.parse(localStorage.getItem(key))).filter(n=>n.body && n.pin === pin)
  const box = el('details')
  box.append(el('summary','Local drafts · ' + notes.length))
  view.append(box)
  if (!notes.length) return
  const picks = []
  for (const note of notes) {
    const choice = el('input')
    choice.type = 'checkbox'
    choice.setAttribute('aria-label','Include ' + note.target)
    const item = el('div',null,'checkrow')
    item.append(choice,row(note.target,{id:note.target},note.status + ' · ' + (note.author || 'Author required') + ' · ' + note.body))
    box.append(item)
    picks.push([choice, note])
  }
  const form = el('form',null,'filters')
  const fields = ['Collection IRI', 'Scope', 'Collection revision'].map(name => {
    const field = el('input')
    field.required = true
    field.placeholder = name
    field.setAttribute('aria-label',name)
    form.append(field)
    return field
  })
  fields[2].value = '1'
  const error = el('p')
  error.setAttribute('role','status')
  form.append(el('button','Export selected drafts'))
  form.onsubmit = event => {
    event.preventDefault()
    const selected = picks.filter(([pick]) => pick.checked).map(([,note])=>note)
    const [collection,scope,revision] = fields.map(field=>field.value.trim())
    const author = selected[0]?.author
    const iri = s => /^[a-z][a-z0-9+.-]*:\S+$/i.test(s || '')
    if (!iri(collection) || /[?#]/.test(collection) || !scope || !/^[1-9]\d*$/.test(revision) ||
        !iri(author) || selected.some(n=>n.author !== author || !n.module?.trim() || !iri(n.evidence))) {
      error.textContent = 'Choose drafts from one author. Supply author, collection and evidence IRIs, a module, a scope and a positive revision.'
      return
    }
    const batch = { collection,revision,author,pin,scope,license:'CC-BY-4.0',
      notes:selected.map(({target,module,status,evidence,body})=>({id:target,target,module,status,evidence,body})) }
    const a = el('a')
    a.href = 'data:application/json;charset=utf-8,' + encodeURIComponent(JSON.stringify(batch))
    a.download = 'reading-notes.json'
    a.click()
    error.textContent = 'Exported ' + selected.length + ' drafts under CC BY 4.0.'
  }
  box.append(form,error)
}

async function workspace(params, signal) {
  const mode = params.get('mode')
  view.append(eyebrow(book.edition.label + ' / Revision ' + book.edition.end), el('h1',mode))
  related.append(eyebrow('Edition'), el('small',pin), row('Coverage',{page:'coverage'}))
  if (mode === 'Implement') return checklist(params, signal)
  if (mode === 'Atlas') {
    const atlas = settings().atlas
    if (atlas) {
      for (const page of book.pages.filter(p => atlas.roles.includes(p.role) || atlas.pages.includes(p.id))) {
        view.append(row(page.label, { page: page.id }, page.role))
      }
      for (const kind of atlas.kinds) view.append(row('Browse ' + kind, { find: '', kind }))
      return
    }
    for (const item of host.catalog) {
      const other = await host.edition(item.pin, signal)
      view.append(link(other.edition.label, { mode:'Read' }, 'section',item.pin), el('p',other.edition.body))
      for (const page of other.pages.filter(p => ['Comparison','Definitions','Registry'].includes(p.role))) {
        view.append(link(page.label,{page:page.id},'section',item.pin))
      }
    }
    return
  }
  if (mode === 'Research') {
    const prefix = 'bookmark/' + pin + '/'
    for (const saved of Object.keys(localStorage).filter(k=>k.startsWith(prefix)).sort()) {
      view.append(row(localStorage.getItem(saved),{id:saved.slice(prefix.length)},'Bookmark'))
    }
    for (const { label, id, note } of settings().research ?? []) {
      view.append(row(label, { id }, note))
    }
    const key = 'queries/' + pin
    const saved = JSON.parse(localStorage.getItem(key) || '[]')
    const filters = JSON.parse(localStorage.getItem('filters/' + pin) || '[]')
    for (const query of filters) {
      const fields = new URLSearchParams(query)
      view.append(row(Array.from(fields, ([k,v])=>v ? k+' = '+v : '').filter(Boolean).join(' · '),
        Object.fromEntries(fields)))
    }
    const form = el('form',null,'filters')
    const field = el('input')
    field.placeholder = 'Save a search'
    field.setAttribute('aria-label',field.placeholder)
    field.required = true
    form.append(field,el('button','Save'))
    form.onsubmit = event => {
      event.preventDefault()
      localStorage.setItem(key, JSON.stringify([...new Set([...saved,field.value])]))
      render().catch(showError)
    }
    view.append(form)
    for (const q of saved) view.append(row(q,{find:q}))
    const download = el('a','Download evidence index')
    download.href = 'data:application/json;charset=utf-8,' + encodeURIComponent(JSON.stringify({
      pin, revision: book.edition.end, source:book.edition.source, queries:saved, filters,
      pages: book.pages.map(p => ({ id:p.id, digest:p.source, graph:p.parent, count:p.body }))
    }))
    download.download = 'evidence.json'
    view.append(download)
  }
  if (mode === 'Review') {
    if (book.reviewed) await editorial(params, signal)
    localNotes()
    if (book.annotated) {
      const load = el('button','Show independent annotations')
      load.onclick = async () => {
        load.disabled = true
        try {
          for await (const {collection,assertion,pin:hash} of book.annotations(signal)) {
            const card = el('article')
            card.append(eyebrow(assertion.kind + ' · ' + assertion.label),row(assertion.source,{id:assertion.source},assertion.body),
              el('small',[collection.label,collection.body,collection.role,assertion.role,hash].join(' · ')))
            load.before(card)
          }
          load.replaceWith(el('p','End of independent annotations.'))
        } catch(error){showError(error)}
      }
      view.append(load)
    }
    const coverage = await allEntries('coverage', {  }, signal)
    const totals = new Map(coverage.entries.map(e=>[e.label,e.body]))
    view.append(el('p','Counts describe the published material. An expected outcome alone cannot establish conformance.','lead'))
    for (const kind of ['requirement','obligation','case','example','definition','observation','verification','failed','unresolved-link','discrepancy','term','witness']) {
      view.append(row(kind + ' · ' + (totals.get(kind) || 0), { find:'',kind }))
    }
    if (theme) {
      const report = el('a', 'Coverage and unresolved jobs', 'section')
      report.href = theme.report
      view.prepend(report)
    } else if (host.catalog.find(c => c.pin === pin)?.print) {
      const report = el('a', 'Open editorial report', 'section')
      report.href = publicationFile('print.html')
      view.prepend(report)
    }
  }
  const groups = {
    Read: ['Overview','Normative','Profile','Guide','Localized','Reference','Definitions','Registry'],
    Learn: ['Map','Guide','Walkthrough','Fixtures','Examples','Companion'],
    Inspect: ['Walkthrough','Corpus','Assets'],
    Compare: ['Comparison'],
    Review: ['Evidence','Observations','Rationale'],
    Research: ['Corpus','Evidence','Observations','Proposal','Archive']
  }[mode]
  if (!groups) throw Error('Unknown workspace')
  if (mode === 'Learn') {
    for (const kind of ['term','example','diagram','grammar']) view.append(row('Explore ' + kind, {find:'',kind}))
  }
  const pages = book.pages.filter(p=>groups.includes(p.role))
  if (!pages.length) view.append(el('p','No matching collection in this edition.'))
  for (const p of pages) view.append(row(p.label,{page:p.id},p.role + ' · ' + p.body + ' entries'))
}

function showError(error) {
  if (error.name === 'AbortError') return
  status.textContent = ''
  view.replaceChildren(el('h2', 'Unable to open this material'), el('p', error.message), link('Back to overview', { home: 1 }))
  view.setAttribute('aria-busy', 'false')
}
async function render() {
  task?.abort()
  task = new AbortController()
  const { signal } = task
  menu(false)
  const params = new URLSearchParams(location.hash.slice(1))
  pin = params.get('edition') || host.catalog[0].pin
  view.setAttribute('aria-busy', 'true')
  status.textContent = 'Reading…'
  book = await host.edition(pin, signal)
  signal.throwIfAborted()
  $('#edition').value = pin
  $('#text').value = params.get('find') || ''
  view.replaceChildren()
  related.replaceChildren()
  view.focus()
  scrollTo(0, 0)
  const id = params.get('id')
  const key = id ? pageKey(id) : params.get('page') || (!location.hash && book.pages.find(p => p.role === 'Walkthrough')?.id)
  navigation(key)
  document.title = book.edition.label + ' · ' + (theme?.title ?? 'isotrip')
  if (params.has('mode')) await workspace(params, signal)
  else if (params.has('find')) await search(params, signal)
  else if (!key) home()
  else {
    const page = book.descriptor(key)
    const path = el('nav',null,'trail')
    path.setAttribute('aria-label','Breadcrumbs')
    path.append(link(book.edition.label,{home:1}),' / ',link(page.label,{page:key}))
    view.append(path)
    document.title = page.label + ' · ' + book.edition.label
    if (page.role === 'Walkthrough') await walkthrough(key, id, signal)
    else if (page.role === 'Map') await diagram(page, id, signal)
    else if (page.role === 'Comparison') await comparison(page, id, params, signal)
    else await browse(page, id, params, signal)
  }
  signal.throwIfAborted()
  status.textContent = ''
  view.setAttribute('aria-busy', 'false')
}
async function applyTheme() {
  const response = await fetch('../theme/theme.json')
  if (!response.ok) throw Error('Missing reader theme')
  const spec = await response.json()
  for (const key of ['title', 'brand', 'section', 'search', 'label', 'home', 'report']) {
    if (typeof spec[key] !== 'string' || !spec[key].trim()) throw Error('Missing theme field ' + key)
  }
  for (const path of [spec.home, spec.report]) {
    if (new URL(path, location.href).origin !== location.origin) throw Error('Expected local navigation')
  }
  const css = el('link')
  css.rel = 'stylesheet'
  css.href = '../theme/theme.css'
  await new Promise((resolve, reject) => {
    css.onload = resolve
    css.onerror = () => reject(Error('Missing reader stylesheet'))
    document.head.append(css)
  })
  const brand = $('.brand')
  brand.href = spec.home
  brand.replaceChildren(brand.querySelector('svg'), spec.brand, el('small', spec.section))
  $('#text').placeholder = spec.search
  return spec
}

async function start() {
  const expected = document.querySelector('meta[name="catalog-sha256"]')?.content
  host = await library(undefined, { bytes: 512 * 1024 ** 2 }, expected)
  if (host.catalog.length > 1) {
    $('#edition').hidden = false
    for (const item of host.catalog) $('#edition').add(new Option(item.title || item.path, item.pin))
    $('#edition').onchange = e => { location.hash = url({ home: 1 }, e.target.value) }
  }
  if (host.catalog[0].reader?.theme) theme = await applyTheme()
  $('#search').onsubmit = e => { e.preventDefault(); location.hash = url({ find: $('#text').value.trim() }) }
  $('#skip').onclick = () => { menu(false); view.focus() }
  document.addEventListener('focusin', event => {
    if (rail.classList.contains('open') && !rail.contains(event.target) && event.target !== $('#menu')) menu(false)
  })
  $('#menu').onclick = () => menu(!rail.classList.contains('open'))
  document.onkeydown = event => {
    if (event.key === '/' && event.target === view) { event.preventDefault(); $('#text').focus() }
    if (event.key === 'Escape') { if (rail.classList.contains('open')) { menu(false); $('#menu').focus() } else if (event.target === $('#text')) view.focus() }
  }
  window.onhashchange = () => render().catch(showError)
  await render()
}
start().catch(showError)

function draft(entry) {
  const box = el('details')
  const edition = { pin, revision: book.edition.end, source: book.edition.source }
  const key = 'draft/' + edition.pin + '/' + entry.id
  const saved = JSON.parse(localStorage.getItem(key) || '{}')
  const body = el('textarea')
  body.value = saved.body || ''
  body.setAttribute('aria-label','Local note')
  const author = el('input')
  author.placeholder = 'Author IRI'
  author.setAttribute('aria-label',author.placeholder)
  author.value = saved.author || ''
  const extra = (name,value) => {
    const input = el('input')
    input.placeholder = name
    input.setAttribute('aria-label',name)
    input.value = value || ''
    return input
  }
  const module = extra('Module',saved.module || 'semantics')
  const evidence = extra('Evidence IRI',saved.evidence)
  const type = select('Status',['interpretation','suggestion','observation','hypothesis','translation','dispute'].map(k=>[k,k]),saved.status || 'interpretation')
  const download = el('a','Export note')
  download.download = 'reading-note.json'
  function update(event) {
    const note = JSON.stringify({...edition,target:entry.id,author:author.value,module:module.value,evidence:evidence.value,
      status:type.value,body:body.value,license:'CC-BY-4.0'})
    if (event) {
      if (body.value) localStorage.setItem(key,note)
      else localStorage.removeItem(key)
    }
    download.href = 'data:application/json;charset=utf-8,'+encodeURIComponent(note)
    download.hidden = !body.value
  }
  box.append(el('summary','Draft a local note'),el('p','Saved in this browser. Export under CC BY 4.0. Clear the text to delete.'),author,module,evidence,type,body,download)
  box.oninput = update
  update()
  return box
}
