// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// Exercise the packaged reader on a local edition, including handoff to annotate.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { reading, reference } from './reading.mjs'

const [binary, playwright, executablePath, axe] = process.argv.slice(2)
const { chromium } = await import(pathToFileURL(resolve(playwright)).href)
const browser = await chromium.launch({executablePath})
const folder = mkdtempSync(join(tmpdir(),'review-'))
try {
  const cwd = join(folder,'source')
  reading(cwd)
  const publisher = (...args) => execFileSync(resolve(binary), args, {cwd})
  const external = 'https://example.org/guide?edition=1&section=2'
  const doc = join(cwd,'reading.md')
  writeFileSync(doc,'  ' + readFileSync(doc,'utf8') + `
  ### ${reference('Check *units*','#R-1')} and \`#\` ###

THE READING. Follow *${reference('the *rule*','#R-1')}* with care. Keep \`*literal*\` intact.

3. Apply the rule.
   1. Read \`value\`.
   2. Check the scale.

> **Use both
> fields.** Keep the result.

# Further checks

Use **$R-1^{2}$** with **[^unit]**.

See ${reference('the **field** guide',external)} and ~~old units~~. Keep \`R-1\` linked.

${reference('Missing','absent.md')}
`)
  const project = join(cwd,'format-spec.tsv')
  const pin = createHash('sha256').update(readFileSync(join(cwd,'sample.bin'))).digest('hex')
  writeFileSync(project,readFileSync(project,'utf8').replace('document\t\tNormative',
    'source\tprofile.md\ndocument\tprofile.md\tProfile\ndocument\t\tNormative').replace('\tReceiver\t','\tReader\t')
    .replace('Consumes the sample',reference('Consult the rule','reading.md#R-1')) +
    'classify\treading.md\tpresence\tcondition\n' +
    'node\trules\tintro\tparagraph\tReading\tREAD SAMPLE. Use the selected definition.\n' +
    'node\trules\tSAMPLE\tterm\tSample\tThe input contains two temperatures.\n' +
    'link\trules#intro\tcites\trules#SAMPLE\n' +
    'page\tboundary\tWalkthrough\tOptional trailer\n' +
    `node\tboundary\ttop\texample\tTrailer\tRead the payload.\tsample.bin\t0\t6\t${pin}\n` +
    `node\tboundary\tdata\tfield\tPayload\tSix bytes.\tsample.bin\t0\t6\t${pin}\n` +
    `node\tboundary\tend\tfield\tTrailer\tNo trailer is present.\tsample.bin\t6\t6\t${pin}\n`)
  writeFileSync(join(cwd,'profile.md'),'# Checks\n\n| ID | `Name` |\n| --- | --- |\n| 1 | `read_all` |\n| 2 | a\\|b |\n| --- | --- |\n')
  publisher('build','--standards')
  publisher('preview','--project','format-spec.tsv')
  const site = join(cwd,'public')
  const catalog = JSON.parse(readFileSync(join(site,'catalog.json')))
  const page = await browser.newPage()
  const errors = []
  page.on('pageerror',e=>errors.push(e.message))
  page.setDefaultTimeout(10000)
  const base = 'https://publication.test/'
  await page.route('https://**/*', route => {
    const url = new URL(route.request().url())
    assert.equal(url.origin+'/',base)
    const name = url.pathname.slice(1) || 'index.html'
    if (name === 'catalog.json') return route.fulfill({json:catalog})
    if (name === 'theme/theme.json') return route.fulfill({json:{
      title:'Samples',brand:'Library',section:'Guide',search:'Find',label:'Read',home:'/',report:'/print.html'
    }})
    if (name === 'theme/theme.css') return route.fulfill({contentType:'text/css',body:':root{--accent:rgb(7 85 80)}'})
    const contentType = {mjs:'text/javascript',wasm:'application/wasm',html:'text/html',css:'text/css'}[name.split('.').pop()]
    return route.fulfill({path:join(site,name),contentType})
  })
  const main = page.locator('main')
  async function go(hash) {
    await page.goto(base+'#'+hash)
    await page.evaluate(()=>new Promise(requestAnimationFrame))
    await page.locator('main[aria-busy=false]').waitFor()
    assert.doesNotMatch(await main.innerText(),/Unable to open/)
  }
  async function scan(width) {
    await page.setViewportSize({width,height:850})
    await page.addScriptTag({path:axe})
    const issues = await page.evaluate(async()=>{
      const check = await window.axe.run(document,{runOnly:{type:'tag',values:['wcag2a','wcag2aa','wcag21a','wcag21aa','wcag22aa']}})
      return {overflow:document.documentElement.scrollWidth>innerWidth,failures:check.violations.map(v=>v.id+" "+v.nodes[0].target+" "+v.nodes[0].failureSummary)}
    })
    assert.deepEqual(issues,{overflow:false,failures:[]},JSON.stringify(issues)+' at '+page.url())
  }
  await go('page=profile.md')
  assert.equal(await main.locator('tbody tr').count(),3)
  assert.equal(await main.locator('tbody tr').first().locator('code').innerText(),'read_all')
  assert.equal(await main.locator('tbody td').count(),6)
  assert.match(await main.locator('tbody td').nth(3).innerText(),/a\|b/)
  assert.match(readFileSync(join(site,'print.html'),'utf8'),/<td>2<\/td><td>a\|b<\/td>/)
  assert.match(readFileSync(join(site,'print.html'),'utf8'),/<td>---<\/td><td>---<\/td>/)
  await go('page=profile.md&skip=5')
  assert.equal(await main.locator('thead th').count(),2)
  assert.equal(await main.locator('thead code').innerText(),'Name')
  assert.equal(await main.locator('tbody td').last().innerText(),'---')
  assert.equal(await main.locator('.contents [aria-current=location]').textContent(),'Checks')
  await go('page=rules')
  const lead = main.locator('.run-in').getByRole('link',{name:'SAMPLE'})
  assert.equal(await lead.count(),1)
  await lead.click()
  await main.locator('article.selected').filter({hasText:'The input contains two temperatures.'}).waitFor()
  await main.getByRole('link',{name:'Consult the rule'}).click()
  await main.locator('article.selected').filter({hasText:'R-1.'}).waitFor()
  assert.equal(await main.getByRole('heading',{name:'Reading a sample',exact:true}).count(),1)
  assert.equal(await main.getByRole('heading',{name:'Presence',exact:true}).count(),1)
  assert.deepEqual(await main.locator('h1').allTextContents(),['Reading a sample','Further checks'])
  assert.equal(await main.locator('h3').innerText(),'Check units and #')
  assert.equal(await main.locator('h3 code').innerText(),'#')
  assert.equal(await main.locator('.contents a').filter({hasText:'Check units and #'}).count(),1)
  assert.equal(await main.locator('strong .math').getByRole('link').innerText(),'R-1')
  assert.equal(await main.locator('strong .math sup').innerText(),'2')
  assert.equal(await main.locator('strong sup a').innerText(),'unit')
  assert.equal(await main.locator('del').innerText(),'old units')
  assert.equal(await main.locator('code a').getByText('R-1',{exact:true}).count(),1)
  const guide = main.getByRole('link',{name:'the field guide'})
  assert.equal(await guide.locator('strong').innerText(),'field')
  assert.equal(await guide.getAttribute('href'),external)
  await page.context().grantPermissions(['clipboard-read','clipboard-write'],{origin:base})
  await main.getByRole('button',{name:'Link options for the field guide'}).click()
  const details = page.getByRole('dialog',{name:'External link'})
  assert.equal(await details.getByLabel('Destination').inputValue(),external)
  await details.getByText('Copy link').click()
  await details.getByText('Link copied').waitFor()
  assert.equal(await page.evaluate(()=>navigator.clipboard.readText()),external)
  await page.keyboard.press('Escape')
  const original = page.url()
  await page.context().route(external,route=>route.fulfill({body:'Guide'}))
  const tab = page.waitForEvent('popup')
  await guide.click()
  const opened = await tab
  assert.equal(opened.url(),external)
  await opened.close()
  assert.equal(page.url(),original)
  const passage = main.locator('article').filter({hasText:'THE READING.'})
  assert.equal(await passage.locator('p em a em').innerText(),'rule')
  assert.equal(await passage.locator('p code').innerText(),'*literal*')
  assert.equal(await main.locator('ol[start="3"] ol li').count(),2)
  assert.equal(await main.locator('blockquote strong').innerText(),'Use both fields.')
  assert.equal(await main.locator('blockquote').innerText(),'Use both fields. Keep the result.')
  const anchor = passage.getByRole('link',{name:/Open paragraph at byte/})
  await anchor.focus()
  await anchor.press('Enter')
  await main.locator('article.selected').filter({hasText:'THE READING.'}).waitFor()
  await passage.getByRole('link',{name:'the rule',exact:true}).click()
  await main.locator('article.selected').filter({hasText:'R-1.'}).waitFor()
  await go('mode=Implement&actor=reader')
  assert.equal(await main.getByRole('option',{name:'Reader',exact:true}).count(),1)
  assert.equal(await main.getByLabel('Reviewed reading.md#R-1').count(),1)
  await go('page=machine')
  assert.equal(await main.locator('figure').count(),2)
  await scan(320)
  await go('page=reading')
  assert.match(await main.locator('figure').innerText(),/offset 32 bits/)
  await go('page=boundary')
  const trailer = main.locator('.field-key a').filter({hasText:'Trailer'})
  await trailer.hover()
  assert.match(await main.locator('.board p').innerText(),/Trailer · Empty at offset 6/)
  assert.equal(await main.locator('.hex [aria-pressed=true]').getAttribute('value'),'0')
  assert.equal(await main.locator('.hex .mark').count(),0)
  await trailer.click()
  await main.getByText('No trailer is present.').waitFor()
  assert.equal(await main.locator('.hex [aria-pressed=true]').count(),0)
  await main.locator('.hex button[tabindex="0"]').press('Enter')
  assert.equal(await main.locator('.hex [aria-pressed=true]').getAttribute('value'),'5')
  await go('page=optional')
  for (let i=0;i<6;i++) {
    await page.locator('.hex button[value="'+i+'"]').click()
    await page.locator('.bits button[aria-label^="Bit '+(i*8)+' "]').waitFor()
    assert.ok(await page.locator('.bits button[aria-pressed=true]').count(), 'Missing highlight at offset '+i)
    for (let j=0;j<8;j++) {
      const bit = page.locator('.bits button').nth(j)
      await bit.press('Enter')
      assert.equal(await bit.getAttribute('aria-pressed'),'true','Bit '+(i*8+7-j))
      assert.ok(await bit.evaluate(el=>el===document.activeElement))
    }
  }
  await go('id=optional%23field-4-0&at=4')
  assert.match(await main.innerText(),/-12\.3/)
  assert.equal(await main.getByText(/Also covers byte 4/).count(),3)
  await main.locator('.hex button[value="5"]').hover()
  assert.match(await main.locator('.board p').innerText(),/Preview 5/)
  assert.match(await main.locator('.board .kicker').last().textContent(),/Bits of byte 4/)
  assert.equal(await main.locator('.hex [aria-pressed=true]').getAttribute('value'),'4')
  for (const width of [1280,320]) await scan(width)
  await go('id=required%23field-1-1')
  assert.match(await main.innerText(),/Absent.*E_EXCLUDED/)
  for (const id of ['reading.md#R-1','reading.md#presence']) {
    await go('id='+encodeURIComponent(id))
    await page.getByText('Draft a local note').click()
    await page.getByLabel('Author IRI').fill('urn:test:author')
    await page.getByLabel('Evidence IRI').fill('urn:test:evidence')
    await page.getByLabel('Local note').fill('Interpretation of '+id)
  }
  assert.equal(await main.locator('.contents [aria-current=location]').textContent(),'Presence')
  await page.evaluate(()=>{
    const write = Storage.prototype.setItem
    Storage.prototype.setItem = function(key,value) {
      if (!key.startsWith('bookmark/')) return write.call(this,key,value)
      Storage.prototype.setItem = write
      throw new DOMException('Storage full','QuotaExceededError')
    }
  })
  const bookmark = page.getByText('Bookmark passage')
  await bookmark.click()
  await page.getByText(/Bookmark change failed/).waitFor()
  assert.equal(await bookmark.getAttribute('aria-pressed'),'false')
  await bookmark.click()
  assert.equal(await main.locator('thead th').count(),3)
  assert.equal(await main.locator('tbody tr').count(),2)
  assert.equal(await main.locator('ul li').count(),2)
  await main.locator('[role=math] sup').waitFor()
  await scan(320)
  await go('mode=Research')
  await main.getByText('Bookmark',{exact:true}).waitFor()
  await go('find=tenths')
  await main.locator('mark').first().waitFor()
  await go('mode=Review&kind=broken-reference')
  assert.equal(await main.locator('.finding').count(),1)
  assert.match(await main.innerText(),/reading.md · line/)
  await main.getByText('Local drafts · 2').click()
  for (const box of await main.getByRole('checkbox').all()) await box.check()
  await main.getByLabel('Collection IRI').fill('urn:collection')
  await main.getByLabel('Scope').fill('Sample')
  await scan(320)
  const downloaded = page.waitForEvent('download')
  await main.getByText('Export selected drafts').click()
  await (await downloaded).saveAs(join(cwd,'batch'))
  publisher('annotate','public/edition','batch','--out','public/notes')
  catalog[0].collections = [{path:'notes',pin:readFileSync(join(site,'notes/root.sha256'),'utf8')}]
  catalog[0].reader = {theme:true}
  await page.reload()
  await page.locator('main[aria-busy=false]').waitFor()
  assert.match(await page.locator('.brand').innerText(),/Library/)
  assert.equal(await main.getByText('Interpretation of reading.md#R-1',{exact:true}).count(),0)
  await main.getByText('Show independent annotations').click()
  await main.getByText('End of independent annotations.').waitFor()
  assert.equal(await main.locator('article').getByText(/^Interpretation of/).count(),2)
  await scan(1280)
  await page.goto(pathToFileURL(join(cwd,'preview/preview.html')).href+'#mode=Review&kind=broken-reference')
  await main.locator('.finding.error').filter({hasText:'absent.md'}).waitFor()
  await main.locator('.finding.error a').first().click()
  await main.locator('article.selected').waitFor()
  await page.evaluate(()=>{location.hash='page=optional'})
  await main.locator('.bits button').first().waitFor()
  assert.deepEqual(errors,[])
  console.log('Verified byte and bit navigation, review, notes, theme, offline preview and reflow')
} finally {
  await browser.close()
  rmSync(folder,{recursive:true,force:true})
}
