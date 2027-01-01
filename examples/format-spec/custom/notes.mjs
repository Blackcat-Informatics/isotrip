// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import { library } from '../host.mjs'

const choices = document.querySelector('select')
const bytes = document.querySelector('section')
const details = document.querySelector('main')
let active
function showError(error) {
  if (error.name !== 'AbortError') details.textContent = error.message
}
async function start() {
  const host = await library()
  const book = await host.edition(host.catalog[0].pin)
  for (const p of book.pages.filter(p => p.role === 'Walkthrough')) choices.add(new Option(p.label, p.id))
  async function inspect(i) {
    active?.abort()
    active = new AbortController()
    const { signal } = active
    const fields = await book.query(choices.value, { kind: 'field', offset: String(i) }, signal)
    const [field] = fields.entries.sort((a,b) => (a.end - a.start) - (b.end - b.start))
    for (const b of bytes.children) {
      b.setAttribute('aria-pressed', String(Number(b.value) === i))
      b.tabIndex = Number(b.value) === i ? 0 : -1
    }
    if (!field) { details.textContent = 'No field annotation for byte ' + i; return }
    const title = document.createElement('h2')
    title.textContent = i + ' / ' + field.label
    details.replaceChildren(title, field.body)
    for (const link of field.links.filter(l => l.relation === 'governed-by')) {
      const rule = await book.lookup(link.target, signal)
      const article = document.createElement('article')
      const stack = [article]
      for (const run of rule.runs) {
        if (run.style === '/') { stack.pop(); continue }
        const parent = stack.at(-1)
        if (!run.style || run.style === 'literal') parent.append(run.text)
        else {
          const leaf = ['code','br','hr','pre'].includes(run.style)
          const tag = leaf || ['strong','em','del','p'].includes(run.style) ? run.style : 'span'
          const element = document.createElement(tag)
          parent.append(element)
          if (leaf) element.textContent = run.text
          else stack.push(element)
        }
      }
      details.append(article)
    }
  }
  async function load() {
    active?.abort()
    active = new AbortController()
    const { signal } = active
    const intro = await book.lookup(choices.value + '#top', signal)
    const data = await book.asset(intro.source, signal)
    bytes.replaceChildren()
    for (const [i, value] of data.entries()) {
      const button = document.createElement('button')
      button.textContent = value.toString(16).padStart(2, '0')
      button.title = 'Byte ' + i
      button.setAttribute('aria-label',button.title + ' · ' + button.textContent)
      button.value = i
      button.onclick = () => inspect(i).catch(showError)
      bytes.append(button)
    }
    await inspect([17, 125, 640, 640][choices.selectedIndex])
  }
  bytes.onkeydown = event => {
    const step = {ArrowLeft:-1, ArrowRight:1}[event.key]
    if (!step) return
    event.preventDefault()
    const next = bytes.children[Number(event.target.value) + step]
    if (next) { next.focus(); next.click() }
  }
  choices.onchange = () => load().catch(showError)
  await load()
}
start().catch(showError)
