// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// Keep the original text and byte positions intact for verification and export.
const field = /^SPDX-(FileCopyrightText|License-Identifier):[ \t]*(.+)$/
function tag(line) {
  const match = field.exec(line.trim())
  if (!match || !match[2].trim()) return null
  return { name: match[1] === 'FileCopyrightText' ? 'Copyright' : 'License', value: match[2].trim() }
}

// Read only complete notice comments at the start of a source document.
// A quoted example or an unrelated comment belongs to the body.
export function notices(source) {
  const tags = []
  let body = source
  for (;;) {
    const comment = /^\s*<!--([\s\S]*?)-->[ \t]*(?:\r?\n|$)/.exec(body)
    if (!comment) break
    const fields = comment[1].trim().split(/\r?\n/).map(tag)
    if (!fields.every(Boolean)) break
    tags.push(...fields)
    body = body.slice(comment[0].length)
  }
  return { tags, body }
}

// The passage model splits a multi-line comment into separate paragraphs.
export function noticeEntry(entry) {
  if (entry.kind !== 'paragraph') return null
  const text = entry.body.trim()
  if (text.startsWith('<!--')) {
    const { tags, body } = notices(text)
    return body ? null : tags[0]
  }
  return tag(text)
}

export function noticeText({ name, value }) {
  return name + ' · ' + value
}
