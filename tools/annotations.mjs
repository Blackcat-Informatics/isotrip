// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// Read the attested publisher's SARIF output in a caller checkout.
import { appendFileSync, readFileSync } from 'node:fs'
import { dirname, isAbsolute, relative, resolve, sep } from 'node:path'

const [report, project] = process.argv.slice(2)
const { runs: [run] } = JSON.parse(readFileSync(report, 'utf8'))
const escape = text => text.replaceAll('%', '%25').replaceAll('\r', '%0D').replaceAll('\n', '%0A')
const property = text => escape(text).replaceAll(':', '%3A').replaceAll(',', '%2C')
const counts = { error: 0, warning: 0, notice: 0, resolved: 0 }
for (const { ruleId, level, message, properties, locations } of run.results) {
  if (properties.state === 'resolved') { counts.resolved++; continue }
  const type = level === 'error' || level === 'warning' ? level : 'notice'
  counts[type]++
  let attributes = 'title=' + property(ruleId)
  if (locations.length) {
    const path = relative(process.cwd(), resolve(dirname(project), properties.source))
    if (isAbsolute(path) || path.split(sep).includes('..')) throw Error('Source outside checkout')
    attributes += ',file=' + property(path) + ',line=' + locations[0].physicalLocation.region.startLine
  }
  console.log('::' + type + ' ' + attributes + '::' + escape(message.text))
}
appendFileSync(process.env.GITHUB_STEP_SUMMARY, '### Specification review\n\n' +
  Object.entries(counts).map(([key, value]) => key + ' ' + value).join(' · ') +
  '\n\nDownload the editorial-review artifact for linked passages and SARIF.\n')
