// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import assert from 'node:assert/strict'
import { resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

const [origin = 'http://127.0.0.1:8380/', playwright, executablePath] = process.argv.slice(2)
const base = new URL(origin)
const { chromium } = await import(playwright ? pathToFileURL(resolve(playwright)).href : 'playwright')
const browser = await chromium.launch(executablePath ? { executablePath } : {})
try {
  const page = await browser.newPage({ viewport: { width: 1390, height: 905 } })
  const errors = []
  const remote = []
  const objects = []
  page.on('pageerror', error => errors.push(error.message))
  await page.route('**/*', route => {
    const url = new URL(route.request().url())
    if (url.origin !== base.origin) {
      remote.push(url.href)
      return route.abort()
    }
    if (url.pathname.includes('/objects/')) objects.push(url.pathname)
    return route.continue()
  })
  const main = page.locator('main')
  async function ready() {
    await page.locator('main[aria-busy=false]').waitFor()
    assert.equal(await main.getByText('Unable to open this material').count(), 0)
  }
  async function go(params) {
    const url = new URL(base)
    url.hash = new URLSearchParams(params)
    await page.goto(url.href)
    await page.evaluate(() => new Promise(requestAnimationFrame))
    await ready()
  }

  await page.goto(base.href)
  await ready()
  assert.equal(objects.length, 3, 'Initial view fetches its page, asset inventory and input')
  const byte = offset => page.getByRole('button').and(page.locator('button[value="' + offset + '"]'))
  const selectedByte = offset => byte(offset).and(page.locator('[aria-pressed=true]'))
  const range = () => page.locator('button.mark').evaluateAll(nodes => nodes.map(b=>Number(b.value)))
  const paint = i => byte(i).evaluate(b=>getComputedStyle(b).backgroundImage)
  assert.equal(await paint(5),await paint(10))
  assert.notEqual(await paint(10),await paint(11))
  const first = await range()
  const original = page.url()
  await byte(16).hover()
  assert.deepEqual(await range(),[16,17,18,19])
  await byte(17).hover()
  assert.deepEqual(await range(),[17])
  await page.locator('.board .kicker').hover()
  assert.deepEqual(await range(),first)
  assert.equal(page.url(),original)
  await byte(17).click()
  await selectedByte(17).waitFor()
  const covering = main.getByRole('link',{name:/Also covers byte 17/})
  await covering.hover()
  assert.deepEqual(await range(),[16,17,18,19])
  assert.equal(await selectedByte(17).count(),1)
  await byte(17).focus()
  await page.keyboard.press('ArrowRight')
  await selectedByte(18).waitFor()
  await page.keyboard.press('ArrowLeft')
  await selectedByte(17).waitFor()
  await page.locator('#related').getByText('P5-5', { exact: true }).click()
  const selected = main.locator('article.selected')
  await selected.waitFor()
  assert.match(await selected.innerText(), /ordinary position/)
  await page.reload()
  await ready()
  assert.match(await selected.innerText(), /ordinary position/)
  await page.locator('#related a[title="walk/01#count"]').click()
  await selectedByte(17).waitFor()

  await go({ page: 'walk/03' })
  await byte(0).click()
  await selectedByte(0).waitFor()
  await page.reload()
  await ready()
  await selectedByte(0).waitFor()

  await go({ page: 'concepts' })
  await page.locator('.map').getByRole('link', { name: 'Commit' }).click()
  await page.locator('.relationships').getByRole('link', { name: 'Fold' }).waitFor()
  for (const key of ['compare/draft', 'compare/isotrip', 'profiles/docs/v2/PF-bundle.md/docs/v2/PF-container.md']) {
    await go({ page: key })
    assert.equal(await main.locator('.pair > div').count(), 2)
  }

  await go({ id: 'cases/P7#P7/read__minimal.json#0' })
  await main.getByText('Expected values', { exact: true }).waitFor()
  await page.keyboard.press('/')
  await page.keyboard.type('P5-5')
  await page.keyboard.press('Enter')
  await page.getByLabel('Object type').selectOption('requirement')
  await ready()
  await main.getByRole('link', { name: /^P5-5/ }).first().waitFor()

  await page.setViewportSize({ width: 390, height: 825 })
  for (const id of ['walk/01#count', 'walk/02#tail', 'walk/03#locator', 'walk/04#locator', 'docs/v2/P5.md#P5-5']) {
    await go({ id })
    assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth), id)
  }
  await page.locator('#menu').click()
  await page.locator('#rail.open').waitFor()
  await page.keyboard.press('Escape')
  assert.ok(!(await page.locator('#rail').isVisible()))

  await page.goto(new URL('custom/', base).href)
  await main.locator('article').first().waitFor()
  await main.getByText(/P5-5/).first().waitFor()
  await byte(18).hover()
  assert.deepEqual(await range(),[16,17,18,19])
  await page.locator('h1').hover()
  assert.deepEqual(await range(),[17])
  assert.deepEqual(remote, [])
  assert.deepEqual(errors, [])
  console.log('Browser verified local-only loading, links, search, comparisons, keyboard and custom view')
} finally {
  await browser.close()
}
