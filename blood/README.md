<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Reading specification editions

The `format_spec` Blood package accepts borrowed bytes. It requests no
capabilities. Use it from a native program or compile the separate
`bridge` package to WebAssembly. Both read the same
[publication](../spec/formats/publication.md). Neither needs Rust at run
time. The example site serves static files.

## Build and test

Use Blood 0.0.23 from this directory. The lockfile pins the CBOR and Markdown packages.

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
Set `outline` to select passages that parse as a single Markdown heading.
A heading keeps its place in the outline under any semantic classification.

A linked entry carries typed links and presentation runs. The shared
reader parses each passage with Blood's `md` package in GitHub Flavored
Markdown mode. A passage is the scope of a link reference definition.
The original body and byte positions remain available for citation.

A run with an empty `style` holds text. The styles `literal`, `code`, `pre`,
`hr` and `br` are leaves. Other styles open containers and `/` closes the
innermost container. An ordered list carries its starting number in
`value`. A task item carries `checked` or `unchecked`. The `cell` events
within a published row retain the citation of that row. Treat source HTML
as text. Render the module and its web assets from the same build.

A run's `target` identifies a resolved citation. A `link` event carries a
parsed destination in `value`. Resolve it against the entry's citation
and asset links after parsing. The explorer opens HTTP and HTTPS links in
a new tab only on activation. Use the arrow beside a label to inspect or
copy its destination without leaving the passage. Other unresolved links
offer their destination for copying. No link or image triggers a fetch
during rendering.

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

Use `book.byteMap(page, signal)` to load a walkthrough's source bytes and
fields. The result's `fieldAt(offset)` returns the narrowest field covering
the byte, breaking ties in publication order. A gap has no field. In the
explorer, each field has a color in the byte map and field list. Hover
over a byte or focus a field link to preview its range. Selection and bit
offsets stay fixed until activation. An empty field shows its offset and
selects no byte.

For a custom page, ship the wasm file and the three modules
`reader.mjs`, `worker.mjs` and `host.mjs` beside the catalog. Import
only `library` from the host. The [independent example](../examples/format-spec/custom/notes.mjs)
uses its own controls and styles. The standalone explorer owns
`index.html`, `style.css`, `explorer.mjs` and `rights.mjs`. Neither view parses
the publication or computes semantic differences.

## Themed publications

Serve the same explorer for every publication. The first catalog record
can set `reader.theme` to `true` to require a sibling directory named
`theme` beside the directory containing the explorer. Supply two files.

- `theme.css` loads after the default stylesheet. Use the custom properties
  in [style.css](web/style.css) for colors and provide local fonts.
- `theme.json` supplies plain text for `brand`, `section`, `title`, `label`
  and `search`. Set `home` and `report` to local URLs relative to the reader
  page. Preserve these destinations in portable copies.

Each record can set `reader.research` to a list of objects with a passage
`id`, `label` and optional `note`. Set `reader.atlas` to an object with lists
of `pages`, `roles` and `kinds` to select pages and search shortcuts.
A single publication hides the selector. Multiple publications retain the
catalog switcher and cross-publication comparisons.

To pin the catalog, set the content of a `catalog-sha256` meta element in
the entry page to the lowercase SHA-256 of the exact `catalog.json` bytes.
Sign the finished page together with the reader and catalog. The host
checks the digest before it starts the worker. Theme files have no role
in selecting publication digests.

The [rights module](web/rights.mjs) reads leading SPDX comments for
display. Use `notices(source)` for a complete document and
`noticeEntry(entry)` for a paragraph. Preserve the source bytes for
citations and downloads. Run `node --test examples/format-spec/rights.test.mjs`
from the repository root.

## Optional supplements

Supply the catalog's `agent` mount to `open` to read typed facts.
When `book.projected` is true, iterate `book.facts(page, signal)`
on a projected page. Each result carries the subject ID, kind, typed
fact and supplement pin. The native verification command accepts
`facts SITE PAGE` for a single published site. The
[publication contract](../spec/formats/publication.md) defines the
fact shapes and their authority.

Supply the trusted host’s `index`, `review`, `searchIndex` and `collections` to `open`.
Each has its own pin and object loader. Use `book.exact(localName)`
for a bounded batch of matches and `book.lookup(entry.body)` for the
chosen target. Iterate `book.claims(fullId)` only for requested notes.
The static host mounts paths from its catalog. Source text never selects
an origin. See the [author example](../examples/format-spec/README.md).

The catalog names the search index `search`. The host binds that entry to
`searchIndex`. Iterate `book.findings(signal)` for the authenticated review,
including the base digest, state, line, target and related passages.
Use `book.search(filter, {role, signal})` for a batch per matching page.
Continue with `book.query` using the same criteria and the next skip
until the reported total is reached. A missing optional index selects
a full scan. A damaged installed index fails the query. Request
`book.annotations(signal)` only after consent to read all mounted claims.

For a native host set `Query.supplement` and `Query.edition_pin` on
directory and page reads. On a review page set `Query.base_pin` to the
body of the verified review header. Use `partition` for local identifiers and
`claim` on a verified header and member. Use `selector` to query a byte
position and `related` to follow a named relation. Check the page digest
from the authenticated directory before exposing any result.

## Reader qualification

Use `blood run verify -- EDITION INDEX NOTES` with the GTS current edition
and an annotation collection targeting `docs/v2/P5.md#P5-5`. The native
consumer checks the same subject as the browser and reports each reading.
The two companion directories are optional. Run
`blood run verify -- review EDITION REVIEW` to verify a review against
the edition digest. To check a packaged site and the draft exchange run
`node examples/format-spec/review.mjs BINARY PLAYWRIGHT CHROMIUM AXE` from
the repository root with the same browser tools as below.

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
