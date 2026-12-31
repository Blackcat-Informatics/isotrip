// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

import assert from 'node:assert/strict'
import { resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

const [origin, playwright, executablePath, axe] = process.argv.slice(2)
const { chromium } = await import(pathToFileURL(resolve(playwright)).href)
const browser = await chromium.launch({ executablePath })
const failures = new Set()
const manual = new Set()
try {
  const page = await browser.newPage()
  page.setDefaultTimeout(45000)
  async function check(route, width) {
    await page.setViewportSize({width, height: 850})
    await page.goto(new URL(route,origin).href)
    await page.reload()
    const custom = route === 'custom/'
    await page.locator(custom ? 'main article' : 'main[aria-busy=false]').first().waitFor()
    assert.equal(await page.getByText('Unable to open this material').count(),0)
    await page.addScriptTag({path:axe})
    const result = await page.evaluate(async () => {
      const {violations,incomplete} = await window.axe.run(document, {
        runOnly:{type:'tag',values:['wcag2a','wcag2aa','wcag21a','wcag21aa','wcag22aa']}
      })
      return {violations:violations.map(v => v.id + ' ' + v.nodes[0].target + ' ' + v.nodes[0].failureSummary),
        manual:incomplete.map(v=>v.id), overflow:document.documentElement.scrollWidth > innerWidth}
    })
    if (result.overflow) failures.add(route + ' overflow at ' + width)
    for (const v of result.violations) failures.add(v)
    for (const v of result.manual) manual.add(v)
    console.log(route,width,result.violations.length,result.overflow)
  }
  for (const mode of ['Read','Learn','Implement','Inspect','Compare','Review','Research','Atlas']) {
    await check('#mode=' + mode,1280)
  }
  for (const width of [1280,320]) {
    for (const route of ['#page=walk%2F01','#id=docs%2Fv2%2FP5.md%23P5-5','custom/']) await check(route,width)
  }
  const selected = page.locator('button[aria-pressed=true]')
  await selected.focus()
  await page.keyboard.press('ArrowRight')
  await page.locator('button[value="18"][aria-pressed=true]').waitFor()
  await page.goto(new URL('#page=walk%2F01',origin).href)
  await page.locator('main[aria-busy=false]').waitFor()
  await page.locator('#menu').focus()
  await page.keyboard.press('Enter')
  assert.ok(await page.locator('#rail a:focus').count())
  await page.keyboard.press('Escape')
  assert.ok(await page.locator('#menu:focus').count())
  await page.locator('#skip').focus()
  await page.keyboard.press('Enter')
  assert.ok(await page.locator('main:focus').count())
  await page.addStyleTag({content:'*{line-height:1.5!important;letter-spacing:.12em!important;word-spacing:.16em!important}p{margin-bottom:2em!important}'})
  assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth > innerWidth),false)
  await page.locator('button[aria-pressed=true]').focus()
  for (let i=0;i<5;i++) {
    await page.keyboard.press('ArrowRight')
    await page.locator('button[aria-pressed=true]:focus').waitFor()
    assert.ok(await page.evaluate(()=> {
      const b = document.activeElement.getBoundingClientRect()
      return b.width >= 24 && b.height >= 24 && b.top >= document.querySelector('header').getBoundingClientRect().bottom
    }))
  }
  console.log('Manual checks', [...manual])
  assert.deepEqual([...failures],[])
} finally {
  await browser.close()
}
