// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// The source stays intact. Positions refer to UTF-8 bytes in the signed file.
const encoder = new TextEncoder()
const size = text => encoder.encode(text).length
const field = /^SPDX-(FileCopyrightText|License-Identifier):[ \t]*(.+)$/

export function notices(source) {
  const tags = []
  let body = source, end = 0
  for (;;) {
    const comment = /^\s*<!--([\s\S]*?)--!?>[ \t]*(?:\r?\n)?/.exec(body)
    if (!comment) break
    const fields = []
    let offset = end + size(comment[0].slice(0, comment[0].indexOf('<!--') + 4))
    for (const line of comment[1].split('\n')) {
      const text = line.trim()
      if (text) {
        const match = field.exec(text)
        if (!match) { fields.length = 0; break }
        const start = offset + size(line.slice(0, line.indexOf(text)))
        const name = match[1] === 'FileCopyrightText' ? 'Copyright' : 'License'
        fields.push({ name, value: match[2], start })
      }
      offset += size(line) + 1
    }
    if (!fields.length) break
    tags.push(...fields)
    end += size(comment[0])
    body = body.slice(comment[0].length)
  }
  return { tags, body, end }
}

// A passage may include several fields or the end of a notice and normal prose.
export function noticeEntry(entry, header) {
  const start = Number(entry.start), end = Number(entry.end)
  if (!['paragraph', 'rationale', 'obligation', 'requirement'].includes(entry.kind) || start >= header.end) return null
  const tags = header.tags.filter(tag => tag.start >= start && tag.start < end)
  const body = end <= header.end ? '' :
    new TextDecoder().decode(encoder.encode(header.body).subarray(0, end - header.end)).trim()
  // Runs omit markup delimiters. Locate the same comment ends in rendered
  // text, then keep the publisher's styles and resolved citation targets.
  const runs = []
  if (body && entry.runs?.length) {
    const prefix = new TextDecoder().decode(encoder.encode(entry.body).subarray(0, header.end - start))
    const count = prefix.match(/--!?>/g)?.length ?? 0
    const text = entry.runs.map(run => run.text).join('')
    const ends = [...text.matchAll(/--!?>/g)]
    const last = ends[count - 1]
    if (last) {
      let skip = last.index + last[0].length
      for (const run of entry.runs) {
        if (!skip) { runs.push(run); continue }
        const value = run.text.slice(skip)
        skip = Math.max(0, skip - run.text.length)
        if (value) runs.push({ ...run, text: value })
      }
    }
  }
  return { tags, body, runs }
}

export function noticeText({ name, value }) {
  return name + ' · ' + value
}
