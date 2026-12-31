<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Publish and explore three editions

The [Rust publisher](../../crates/isotrip-format-spec/) builds a
[specification publication](../../spec/formats/publication.md) from a
closed directory of trusted source files and a tab-separated recipe.
The [Blood reader](../../blood/README.md) opens the result. The example
includes GTS v2, its first implementer draft and the isotrip 0.3 draft.

## Reproduce the library

Run from the repository root. Install the repository Rust toolchain,
Blood 0.0.23, Python 3.11 or later, Node, Git, GNU tar, GNU coreutils and
Zstandard. Use a local [GTS checkout](https://github.com/Blackcat-Informatics/gmeow-gts)
containing the two commits in the recipes. Supply the root of an extracted
GTS corpus archive containing `vectors/v2` as the third argument to
`sources.sh`. Follow the [upstream instructions](https://github.com/Blackcat-Informatics/gmeow-gts/blob/58ba62db7c71b7c71524b1b1dea11e3d0c025b18/vectors/v2/ABSENT.md)
for the files held outside Git. Allow about 8 GiB for the two source trees
and output, plus the normal build caches. Use fresh directories.

```sh
mkdir -p .stage
bash examples/format-spec/sources.sh ~/Active/gmeow-gts .stage/books ~/Active/gmeow-gts/.stage/expanded
bash examples/format-spec/build.sh .stage/books .stage/explorer
node examples/format-spec/verify.mjs .stage/explorer
(cd blood && blood run verify -- ../.stage/explorer/current)
python3 -B -m http.server 8380 --bind 127.0.0.1 --directory .stage/explorer
```

Open [the explorer](http://127.0.0.1:8380/) and the
[custom field notes](http://127.0.0.1:8380/custom/). The output contains
everything needed to serve the editions offline. Trust the local catalog
only when it comes from the verified publication build. No sibling checkout
is needed when reading the result.

1. Select byte 17 or use the arrow keys. Follow P5-5 and compare the
   counts in P5-3 and P5-8. Use the inverse links to return to the example.
2. Compare the torn input at byte 125. Inspect the two closing locators
   at byte 640. The first selects the earlier index and the second the last.
3. Open a corpus case and compare its expected result with the source
   description. Inspect any discrepancies. Witness names identify upstream
   tests. The engine matrix supplies aggregate observations. No local
   engine run is implied.
4. Open Comparison to inspect changed requirement wording, profiles and
   cross-format correspondences. Press `/` to search or choose an object
   type and collection. Bookmark any selected entry.

The current export contains all Markdown under the selected documents,
the IETF material, localized guides, proposals, companions, normative
parts, profiles, worked examples, supplemental collections, packed and
expanded corpus files, schedule, implementation evidence and licenses.
Cited support files and the archived specifications are also included.
Unresolved relative links in the archive appear in the evidence index.
The [source selection](sources.sh) pins the exact commits. The
[schedule export](schedule.py) uses the upstream comparison plan to
obtain per-job expected values and authenticated derived inputs. Source
code supplied as evidence remains inert. The draft preserves its original
corpus and documents. The isotrip sample includes its specification,
definition examples and wire vectors. Neither receives the current
edition's job classifications.

## Author a publication

Run `isotrip-format-spec RECIPE INPUT OUTPUT MAX_PART_BYTES [PEERS]`
after building the crate. The output must be fresh and outside the input.
The example selects a 512 MiB limit per source and encoded part.
The recipe has one record per line with literal tab separators. Blank
lines and lines starting with a hash are ignored. Use the
[isotrip recipe](isotrip.tsv) for a small edition and the
[current recipe](current.tsv) for the full declaration set.

| Directive | Operands in order |
| --- | --- |
| `edition` | Absolute IRI without query or fragment, revision, title, summary, upstream commit, license path |
| `authoring` | Source suffix for the outline operation, RDF graph media type |
| `inventory` | SHA-256 of the UTF-8 path-sorted list of file digests, two spaces, path and line feed |
| `document` | First matching path prefix, collection, optional comma-separated rule prefixes or fixture prefix, optional check section or registry classification |
| `classify` | Document path, section identifier and semantic kind |
| `page` | Key, collection and title |
| `node` | Page, local identifier, kind, label, text and optionally source path, start, end and source digest |
| `link` | Full source ID, relation and full destination ID |
| `suite` | Corpus folder, part document directory, verified schedule path |
| `evidence` | Source line evidence table path and kind |
| `exceptions` | Unresolved comparison table path |
| `profiles` | Produce a comparison for every pair of profile documents |
| `compare` | Peer directory key, exact directory digest and mode of `requirements` or `alignments` |
| `align` | Peer key, relationship, local ID, peer ID, label and rationale |
| `expect` | Coverage key and required count |

The first two records are required in order. Put declarations before their
uses. All original files become content-addressed assets. Pin the inventory
to detect omitted or changed input. An edition revision and its installed
pin belong together. Rebuild peer editions before updating comparisons.

Run `cargo test --release --locked -p isotrip-format-spec` for the small
publication and refusal cases. The full verification commands above cover
the edition pins, linked examples, comparisons and both reader targets.

Use `node examples/format-spec/verify.mjs .stage/explorer --full` to
check every page, graph and asset digest and reconcile the GTS inventory.
With the local server running, use `node examples/format-spec/browser.mjs`
from an environment with Playwright and Chromium. To use an existing
installation, pass the server URL, the path to Playwright’s `index.mjs`,
and the Chromium executable path. The browser test blocks requests outside
the local server and checks both views.
