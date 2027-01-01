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
function prose(node, entry) {
  if (entry.notice) {
    node.append(...entry.notice.tags.map(rights))
    entry = entry.notice
  }
  if (!entry.runs.length) { node.append(entry.body); return }
  for (const run of entry.runs) {
    const span = el(['strong','code'].includes(run.style) ? run.style : 'span')
    span.append(run.target ? link(run.text, { id: run.target }) : run.text)
    node.append(span)
  }
}
function inspect(e) {
  related.replaceChildren(eyebrow(e.role + ' / ' + e.kind), el('h2', e.label))
  const citation = el('details')
  const cite = el('a','Download citation')
  const reference = [book.edition.label, book.edition.id, book.edition.source, 'Revision ' + book.edition.end, pin, e.id].join('\n')
  cite.download = 'citation.txt'
  cite.href = 'data:text/plain;charset=utf-8,' + encodeURIComponent(reference)
  citation.append(el('summary','Cite this passage'), el('small',reference),el('br'),cite)
  related.append(citation, draft(e))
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
      const label = local(id) === 'top' ? book.descriptor(key).label :
        rel === '~governed-by' ? book.descriptor(key).label + ' · ' + local(id) : local(id)
      const a = link(label, { id })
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
  const { entries } = await book.query(key, { take: 512 }, signal)
  const [intro, ...fields] = entries
  const data = await book.asset(intro.source, signal)
  const requested = new URLSearchParams(location.hash.slice(1)).get('at')
  const selected = id === intro.id && requested != null ? intro :
    id && id !== intro.id ? fields.find(f => f.id === id) : fields[0]
  if (!selected) throw Error('Missing field')
  view.append(eyebrow('Guided reading / ' + data.length + ' bytes'), el('h1', intro.label), el('p', intro.body, 'lead'))
  const board = el('div', null, 'board'), grid = el('div', null, 'hex')
  const caption = el('p')
  caption.setAttribute('aria-live','polite')
  board.append(eyebrow('Byte offset  /  Hexadecimal'), grid, caption)
  view.append(board)
  const active = el('div')
  view.append(active)
  let cursor = Number(selected.start), selection = 0, currentField = selected
  function highlight(field, offset) {
    currentField = field
    cursor = offset
    if (!grid.querySelector('button[value="' + cursor + '"]')) windowAt(cursor)
    for (const byte of grid.querySelectorAll('button')) {
      const i = Number(byte.value)
      byte.classList.toggle('mark', i >= field.start && i < field.end)
      byte.setAttribute('aria-pressed', String(i === offset))
      byte.tabIndex = i === offset ? 0 : -1
    }
    caption.textContent = 'Offset ' + offset + '   /   0x' + data[offset].toString(16).padStart(2, '0') + '   /   ' + field.label
    active.replaceChildren(eyebrow('Bytes [' + field.start + ', ' + field.end + ')'), el('h2', field.label), el('p', field.body, 'lead'))
    for (const other of fields) {
      if (other.id !== field.id && offset >= other.start && offset < other.end) {
        active.append(row('Also covers byte '+offset+' · '+other.label, {id:other.id, at:offset},
          'Bytes ['+other.start+', '+other.end+')'))
      }
    }
    inspect(field)
  }
  async function choose(offset) {
    const current = ++selection
    const found = await book.query(key, { kind: 'field', source: intro.source, offset: String(offset) }, signal)
    if (current !== selection) return
    const [field] = found.entries.sort((a, b) => (a.end - a.start) - (b.end - b.start))
    highlight(field || intro, offset)
    history.replaceState(null, '', url({ id: (field || intro).id, at: offset }))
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
      const button = grid.querySelector('button[value="'+cursor+'"]')
      highlight(currentField, cursor)
      if (focused) button.focus()
    }
  }
  fit()
  window.addEventListener('resize', fit, {signal})
  function windowAt(at) {
    grid.replaceChildren()
    const start = Math.max(0, Math.floor(at / width) - 12) * width
    for (let i = start; i < Math.min(data.length, start + 48 * width); i++) {
    const value = data[i]
    if (i % width === 0) grid.append(el('small', String(i).padStart(4, '0')))
    const b = el('button', value.toString(16).padStart(2, '0'))
    b.value = i
    b.title = 'Byte ' + i + ' · ' + b.textContent
    b.setAttribute('aria-label', b.title)
    b.onclick = () => choose(i).catch(showError)
    grid.append(b)
    }
  }
  const jump = el('input')
  jump.type = 'number'
  jump.min = 0
  jump.max = data.length - 1
  jump.setAttribute('aria-label','Go to byte')
  jump.placeholder = 'Go to byte'
  jump.onchange = () => {
    if (jump.value && jump.reportValidity()) choose(jump.valueAsNumber).catch(showError)
  }
  board.prepend(jump)
  grid.onkeydown = e => {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -width, ArrowDown: width }[e.key]
    if (!step) return
    e.preventDefault()
    if (cursor + step < 0 || cursor + step >= data.length) return
    if (!grid.querySelector('button[value="' + (cursor + step) + '"]')) windowAt(cursor + step)
    const button = grid.querySelector('button[value="' + (cursor + step) + '"]')
    if (button) { button.focus(); button.click() }
  }
  const offset = Number(requested ?? cursor)
  highlight(selected, Number.isInteger(offset) && offset >= selected.start && offset < selected.end ? offset : cursor)
  grid.scrollTop = grid.querySelector('[aria-pressed=true]').offsetTop - grid.offsetTop - grid.clientHeight / 2
  const actions = el('div', null, 'actions')
  for (const edge of intro.links.filter(e => e.relation !== 'source' && !e.relation.endsWith('example'))) {
    actions.append(link(edge.relation === 'case' ? 'Expected result' : edge.relation === 'explained-by' ? 'Explanation' : 'Compare counterpart', { id: edge.target }))
  }
  view.append(actions, el('h2', 'Fields'))
  for (const f of fields) view.append(row(f.start + '–' + (f.end - 1) + '   ' + f.label, { id: f.id }))
}

async function diagram(page, id, signal) {
  const { entries } = await book.query(page.id, {}, signal)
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
      const checks = await book.query(pageKey(doc), { kind: 'check', take: 512 }, signal)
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
  view.append(eyebrow(page.role + ' / ' + page.id), el('h1', page.label))
  inspect(selected)
  const doc = !['Assets','Evidence','Corpus'].includes(page.role)
  if (selected.kind === 'case') {
    const target = selected.links.find(e => e.relation === 'expectation')
    if (target) {
      const data = await book.asset(local(target.target), signal)
      view.append(eyebrow('Expected values'), el('pre', new TextDecoder('utf-8', { fatal: true }).decode(data)))
    }
  }
  if (doc) {
    localStorage.setItem(pin, selected.id)
    const headings = await book.query(page.id, { kind: 'section', take: 512 }, signal)
    if (headings.total) {
      const contents = el('details', null, 'contents')
      contents.append(el('summary', 'Sections in this document'))
      for (const section of headings.entries) contents.append(row(section.label, { id: section.id }))
      view.append(contents)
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
  for (const entry of entries) {
    if (!doc) {
      const a = row(entry.label, { id: entry.id }, ['count','measure'].includes(entry.kind) ? entry.body : entry.kind)
      if (entry === selected) a.classList.add('selected')
      view.append(a)
      continue
    }
    if (entry.kind === 'document' || entry.boundary) continue
    const block = el('article', null, entry === selected ? 'selected' : '')
    block.append(link('§  ' + entry.kind + '   /   ' + entry.start, { id: entry.id }))
    if (entry.kind === 'table') block.append(el('small', entry.label))
    else if (['section','fixture','layout','procedure','encoding','registry','applicability'].includes(entry.kind)) block.append(el('h2', entry.label))
    else if (['grammar','diagram','row','assignment','observation','check'].includes(entry.kind)) block.append(el('div', entry.body, 'raw'))
    else prose(block, entry)
    view.append(block)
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
  const counts = await book.query('coverage', { take: 512 }, signal)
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
          entry.notice ? 'Document metadata' : entry.kind + ' · ' + entry.body.slice(0, 100)))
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
  const role = params.get('actor') || ''
  const actor = select('Role', [['','All passages'],['reader','Reader'],['writer','Writer'],['decoder','Decoder'],['encoder','Encoder']], role)
  const profile = select('Profile', [['','All profiles'], ...book.pages.filter(p => p.role === 'Profile').map(p => [p.id,p.label])], params.get('profile') || '')
  profile.onchange = actor.onchange = () => { location.hash = url({ mode: 'Implement', actor: actor.value, profile: profile.value }) }
  const progress = el('p')
  progress.setAttribute('role','status')
  view.append(actor, profile, progress, el('p','Role filters match words in the passage. Checkmarks are personal notes.'))
  const items = []
  function count() {
    progress.textContent = items.filter(item => item.checked).length + ' of ' + items.length + ' passages reviewed'
  }
  for (const page of book.pages.filter(p => p.role === 'Normative' || (p.role === 'Profile' && (!profile.value || p.id === profile.value)))) {
    let skip = 0
    for (;;) {
      const part = await book.query(page.id, { text: role, skip, take: 100 }, signal)
      for (const e of await passages(book, part.entries, signal)) {
        if (!['requirement','obligation','check'].includes(e.kind) && !/\b(MUST|MAY|SHALL|SHOULD|REQUIRED|RECOMMENDED|OPTIONAL)\b/.test(e.body)) continue
        if (['grammar','diagram','table','document'].includes(e.kind)) continue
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
    const coverage = await book.query('coverage',{take:512},signal)
    const totals = new Map(coverage.entries.map(e=>[e.label,e.body]))
    view.append(el('p','Counts describe the published material. An expected outcome alone cannot establish conformance.','lead'))
    for (const kind of ['unresolved-link','discrepancy','obligation','requirement','term','observation','witness','case']) {
      if (totals.has(kind)) view.append(row(kind + ' · ' + totals.get(kind), { find:'',kind }))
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
  const edition = { pin, revision: book.edition.source }
  const key = 'draft/' + edition.pin + '/' + entry.id
  const saved = JSON.parse(localStorage.getItem(key) || '{}')
  const body = el('textarea')
  body.value = saved.body || ''
  body.setAttribute('aria-label','Local note')
  const author = el('input')
  author.placeholder = 'Author IRI'
  author.setAttribute('aria-label',author.placeholder)
  author.value = saved.author || ''
  const type = select('Status',['interpretation','suggestion','observation','hypothesis','translation','dispute'].map(k=>[k,k]),saved.status || 'interpretation')
  const download = el('a','Export note')
  download.download = 'reading-note.json'
  function update() {
    const note = JSON.stringify({...edition,target:entry.id,author:author.value,
      status:type.value,body:body.value,license:'CC-BY-4.0'})
    if (body.value) localStorage.setItem(key,note)
    else localStorage.removeItem(key)
    download.href = 'data:application/json;charset=utf-8,'+encodeURIComponent(note)
    download.hidden = !body.value
  }
  box.append(el('summary','Draft a local note'),el('p','Saved in this browser. Export under CC BY 4.0. Clear the text to delete.'),author,type,body,download)
  box.oninput = update
  update()
  return box
}
