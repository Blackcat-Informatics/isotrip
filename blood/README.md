<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Reading specification editions

The `format_spec` Blood package accepts borrowed bytes. It requests no
capabilities. Use it from a native program or compile the separate
`bridge` package to WebAssembly. Both read the same
[publication](../spec/formats/publication.md). Neither needs Rust at run
time. The example site serves static files.

## Build and test

Use Blood 0.0.23 from this directory. The lockfile pins the CBOR package.

```sh
blood pkg fetch
blood check
blood lint
blood test
mkdir -p dist
blood build bridge --target wasm32-unknown-unknown --emit cdylib --opt s -o dist/reader.wasm
```

[Build the editions](../examples/format-spec/README.md) before running
`blood run verify -- ../.stage/explorer/current`. The
[native consumer](verify/src/main.blood) follows byte positions and
checks inverse links. Depend on [format_spec](format-spec/package.blood)
alone for a native reader.

## Native queries

Use `lookup(directory, pin, "", key, limits)` for a page descriptor. Fetch
the object named by its `source` digest. Pass that digest, the page key
and the object's bytes to `query` or `lookup`. Check the returned asset
digest with `verify` before presenting original bytes. The host controls
all file access.

A `Query` intersects exact ID, kind, source, offset, relation and target
filters with an ASCII case-insensitive substring of the label, ID or
body. Other Unicode characters match literally. Use decimal strings for
byte offsets, including values above the exact integer range of browser
numbers. A result carries the total match count and position of the first
returned entry before filtering. Use `skip` and `take` for pagination.
A linked entry carries typed links and inline text runs. Treat all text as
inert. Only resolved citations have interactive targets.

Set byte, row and hit limits in `Limits`. Check cancellation before each
synchronous page scan. Errors carry a `Refusal.reason`. A missing exact
lookup fails, while a query with no matches succeeds.

## Browser hosts

Use [reader.mjs](web/reader.mjs) for a host-supplied loader and a wasm
instance. The host authorizes the pin separately and returns a
`Uint8Array` for the key `root` or a validated object digest. Reserve
an output budget large enough for the selected rows.

```js
import { engine, open } from './reader.mjs'

const run = await engine(wasmBytes)
const book = await open({ run, load, pin, limits: { hits: 64 } })
const field = await book.lookup('walk/01#count')
const rules = field.links.filter(edge => edge.relation === 'governed-by')
const rule = await book.lookup(rules[0].target)
const bytes = await book.asset(field.source)
const fields = await book.query('walk/01', { kind: 'field', offset: '17' })
```

Use `book.search(filter, { role, signal })` as an async iterator over
matching pages. Use a separate abort signal per navigation. The
[static host](web/host.mjs) loads the trusted catalog, streams bounded
responses and runs the reader in a worker. Aborting stops fetches and
discards stale replies. A running synchronous scan finishes in the worker.
The default loader budget is 16 MiB per part, 32 MiB of cached input and
8 MiB of response space. Set `bytes`, `cache`, `output`, `rows` or
`hits` in the host limits to match the collection and device.

For a custom page, ship the wasm file and the three modules
`reader.mjs`, `worker.mjs` and `host.mjs` beside the catalog. Import
only `library` from the host. The [independent example](../examples/format-spec/custom/notes.mjs)
uses its own controls and styles. The standalone explorer owns
`index.html`, `style.css` and `explorer.mjs`. Neither view parses
the publication or computes semantic differences.

## Optional supplements

Supply the trusted host's `index` and `collections` to `open`.
Each has its own pin and object loader. Use `book.exact(localName)`
for a bounded batch of matches and `book.lookup(entry.body)` for the
chosen target. Iterate `book.claims(fullId)` only for requested notes.
The static host mounts paths from its catalog. Source text never selects
an origin. See the [author example](../examples/format-spec/README.md).

For a native host set `Query.supplement` and `Query.edition_pin` on
directory and page reads. Use `partition` for local identifiers and
`claim` on a verified header and member. Use `selector` to query a byte
position and `related` to follow a named relation. Check the page digest
from the authenticated directory before exposing any result.

## Reader qualification

Use `blood run verify -- EDITION INDEX NOTES` with the GTS current edition
and an annotation collection targeting `docs/v2/P5.md#P5-5`. The native
consumer checks the same subject as the browser and reports each reading.
The two companion directories are optional.

Run the [accessibility check](../examples/format-spec/accessibility.mjs)
with Node, passing the local site URL, Playwright module path, Chromium
executable and an axe-core 4.10.3 browser script. Run the browser check
on the same three editions. The scope covers both readers, the eight
workspaces, guided byte selection and passage links. The checks exercise
WCAG 2.2 A and AA rules, 320 CSS pixel reflow, text spacing, keyboard
selection, focus return and bypass navigation. Inspect contrast, focus
visibility, text alternatives, language and reading order on each new
publication. A passing automated scan alone cannot establish conformance
of arbitrary source material.
