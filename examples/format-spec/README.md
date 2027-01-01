<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Publish an existing specification

Extract a native command archive with the publisher. Keep the adjacent
`blood` directory. Run the following commands from the project root with
the extracted directory on PATH. Use fresh output directories.

```sh
isotrip-format-spec preview docs/SPEC.md --standards
isotrip-format-spec init docs
```

Open `preview/preview.html` offline in a current browser. Print
`preview/print.html` and review its findings. The single source preview
does not grant redistribution rights. For a public edition edit
`docs/format-spec.tsv`. Keep literal tabs. Fill the seven edition fields
as in this example and supply a nonempty license file inside the directory.

```text
edition	https://example.org/spec	1	Storage specification	Reader guide	v1	LICENSE
```

Review each source row. Paths are relative to the project file. The
initializer lists visible Markdown files recursively. Select additional
assets explicitly. The source inventory includes the license. Symlinks
in selected paths fail the build. The default part limit is 16 MiB.
Set `--limit BYTES` to change it. For a local build from source pass
`--reader blood/dist/reader.wasm` with the Blood notices beside the module.

```sh
isotrip-format-spec check --project docs/format-spec.tsv --standards
isotrip-format-spec build --project docs/format-spec.tsv --standards
```

Serve `public/` as static files. Retain each revision and its root digest.
Use `--base previous/` or `--base previous/edition` to compare against a
prior site. Both paths use the same review.
The publisher verifies the earlier review against its edition and matches
active findings, including changes and stale evidence. For an edition
without a review it recomputes the source checks. A damaged review stops
the comparison. SARIF paths include the project directory relative to the
working directory when the project is inside it.
A broken reference fails the check. Open `check/print.html` to follow the
links to the passages. `review.txt` and `review.sarif` carry the same codes
and source ranges. Invalid declarations stop publication before a report
can be built. Use `--standards` to check applicability, case links,
registry assignments and language. Use `--strict` on a check to fail on
warnings as well. Topic reminders stay advisory. Verify normative force
and scope against the original. Checklist progress and bookmarks stay in
the browser under the edition digest.

In a built site choose Review to filter findings by document, code,
severity, implementation role or change since the base. Follow a passage
or open its verified source. A stale observation calls for another run.
A change to the sample bytes requires reassessment even when the
acceptance result stays the same.
A failed run needs an explicit result. Review lists available examples,
cases, definitions, observations, failures and verification records
separately. A record count alone cannot establish conformance.

Call the reusable [CI job](../../.github/workflows/format-spec.yml) from
a workflow job with `uses` pointing to
`Blackcat-Informatics/isotrip/.github/workflows/format-spec.yml@COMMIT`.
Pin a reviewed workflow commit and supply the released numeric
`version` and `project` path as inputs. It requires an attested native
release containing the publisher and `annotations.mjs`. For a nonpublishing
rehearsal supply the same numeric version, the publisher workflow run ID
in `snapshot_run` and its full main commit in `snapshot_commit`. The job
checks origin and attestation before running the publisher. Set `strict`
to fail on warnings. The job uploads the editorial report on a failed
check, or the diagnostic log if publication stopped earlier. A successful
run also produces the static site. Deployment stays with the project.

## Ask the native reader

Start at `public/llms.txt` for text links or run the packaged command
from a site directory. No Node runtime is required. Choose a trusted
local catalog or supply its independently obtained digest with
`--catalog-pin`. Use `--catalog PATH` outside the site. The catalog
selects relative directories. Text and links never select files to open.

```sh
isotrip-format-spec query list
isotrip-format-spec query search commit --kind requirement --page docs/v2/P5.md --edition current --json
isotrip-format-spec query explain P5-5 --edition current
isotrip-format-spec query implement --actor writer --profile PF-stream --edition current
isotrip-format-spec query evidence P5-5 --depth 2 --edition current
isotrip-format-spec query impact P5-5 --edition current
isotrip-format-spec query compare --base draft --edition current
```

Use the walkthrough site for the first two commands below and a site or
check report with a review for the third.

```sh
isotrip-format-spec query inspect optional --byte 4
isotrip-format-spec query inspect required --bit 33
isotrip-format-spec query review --severity warning
```

Use an exact edition path, title or digest. Resolve full IDs first, then
local names, then labels. Supply multiple identifiers to batch a lookup.
Ambiguous results list candidates. Select the full ID to disambiguate.
Search matches all terms across IDs, labels and bodies, folding ASCII
case. Use `--role`, `--kind` and `--page` to narrow the search.
The implementation view selects obligations by subject token or declared
role and profile page. Check applicability in context. Comparisons match
requirement IDs only in a common namespace. For independent notes pass
`--collection DIGEST` for each authorized collection.

Choose `--format markdown`, `--json` or `--format jsonl`. Structured
answers name the columns once. Zip them with each row. The line stream
starts with the metadata followed by one row per line. The exact flag
means the text matches the cited original bytes. Read the role, kind and
supplement header before attributing authority. Follow the suggested
queries with the same selection. Include `--expand` to retain all links
and `--depth N` to change the traversal distance from one hop.

The default page budget is 8192 bytes including metadata. Repeat the same
request with `--cursor TOKEN` while rows remain. Increase `--budget` if
a complete record cannot fit. Empty matches, missing IDs, ambiguity,
unsupported operations and budget exhaustion have distinct statuses.
Damaged inputs and invalid cursors fail the command. Use `--limit BYTES`
to change the 16 MiB input part ceiling. Use `--stats` for bytes read.
The Rust API provides `agent::Library::request` for one query and
`Library::open` with `query` and `export` for repeated requests.
Pass an isotrip cancellation token for each operation.

### Ingest offline

```sh
isotrip-format-spec export --catalog public/catalog.json --out knowledge
isotrip-format-spec verify knowledge --pin "$TRUSTED_MANIFEST_DIGEST"
python3 -B ingest.py knowledge "$TRUSTED_MANIFEST_DIGEST" library
isotrip-format-spec query list --catalog library/catalog.json
```

Export prints the manifest digest. Transfer it independently with the
trust information for the catalog. Repeat `--edition` to select a subset.
The reference importer requires Python 3.11 or later. Supply
`--prior library` with a fresh destination on the same filesystem to reuse
verified files by hard link. Keep both libraries immutable. Use
`--limit 536870912` on export and verification for the large reference
fixtures. See the [publication contract](../../spec/formats/publication.md)
for schemas and the proposed MCP interface.

### Measure answer quality

Run `node examples/format-spec/measure.mjs BINARY LIBRARY ATLAS` from
the repository root with Node 24, the three complete reference editions
and the 48 mapping assessments. The read-only run takes seconds, starts
a fresh native process per query and reports response bytes, bytes read,
latency, query count, source checks and unsupported claims in the tested
cases. It also checks the linked text pages and the 4096-byte search
budget against the full Blood response.

## Explain a file

Run these commands at the repository root with the extracted publisher on
PATH. The [reading example](reading.mjs) prepares a fresh directory with
the selected declaration bytes, pins, prose, sample and project file.

```sh
node examples/format-spec/reading.mjs sample
isotrip-format-spec build --standards --project sample/format-spec.tsv
isotrip-format-spec refs public/edition --out lookup
isotrip-format-spec preview --project sample/format-spec.tsv
```

Open the served site or the self-contained `preview/preview.html`.
Select byte 4 in the optional example. From low
bit to high bit, 0x55 holds two temperature presence flags, level code
one and the low four bits of the load. Select a bit to follow its field
to the definition. The second temperature is absent. Compare the same
bytes under the required definition to see `E_EXCLUDED`. A malformed
physical image stops publication. The mapping page independently checks
a directed row mapping against its two endpoints.

To start with prose alone, mark a rule with `**R-1.**` and list the
document as normative. Build once and find the full passage identifier
in `lookup/references.tsv`. Use the commented rows from `init` to add
a role, examples and a revision-specific observation. Keep the source
rows for both pin and declaration. Add the mapping after its endpoints.
Changing an asset requires a new inventory commitment where one is set.

Use `page`, `node` and `link` for the following declarations. Keep each
identifier unique within its page and give every edge its full endpoints.

| Subject | Relation | Object |
| --- | --- | --- |
| Implementation role | `defines` | Requirement |
| Requirement | `applies-to`, `exception` | Profile or exception |
| Requirement | `positive`, `negative` | Example, fixture or case. A negative link can also name a refusal |
| Field | `governed-by` | Requirement |
| Field | `order`, `count`, `unit`, `default`, `identity`, `bound` | Named constraint or value |
| State or production | Transition name or `contains` | Next state or production on the same Map page |
| Case | `input`, `expectation`, `observation` | Fixture, expected value or observed result |
| Observation | `implementation`, `verification` | Implementation with revision or independent verification record |
| Refusal | `precedes`, `recovery` | Later error or recovery step |
| Comparison | `transform`, `witness`, `inverse` | Named operation or evidence |

Use the node kinds `role`, `requirement`, `profile`, `case`, `fixture`,
`example`, `refusal`, `implementation`, `observation`, `failed` and
`verification` for those records. The Map collection draws relationships
among `production` and `state` nodes. These descriptive edges supply
navigation and evidence. Only pinned declarations select operations.
Keep independent interpretations in a separate collection.

## Discover and review material

A trusted tab-separated list names each provider, access mode, public
HTTPS URL and rights statement. For example, use these rows in a local
file named `providers`.

```text
iana	fetch	https://www.iana.org/assignments/media-types/application/json	Review reuse terms
archive	metadata	https://www.nationalarchives.gov.uk/PRONOM/	Reference only
```

Run `isotrip-format-spec discover providers iana --out docs/review`.
Only this command contacts named sources. It needs curl for fetched
records. Supply exact URLs for repository revisions, registry records,
standards, archives or scholarly results. Redirects fail. A metadata
record requires no download. Inspect `candidates.tsv` and the bytes,
confirm redistribution terms and copy approved rows into the project.
Prefix the path in each pinned row with `review/`. Keep the digest.
Build checks each digest offline and includes the selected records in
`PROVENANCE`. If the name is occupied, the publisher chooses the first
free numbered suffix starting at `PROVENANCE-1`. Leave unapproved rows out. A digest binds bytes and
cannot establish the right to redistribute them.

## Add an independent reading

Run `isotrip-format-spec annotate public/edition notes --out public/notes`.
For browser drafts, enter an author IRI, module, evidence IRI and note
on each passage. In Review open Local drafts, select drafts by one author,
supply a collection IRI, revision and scope, then export the selection.
Pass the downloaded file in place of `notes`. The batch preserves multiline
text and carries the edition digest and CC BY 4.0 license. Importing
requires a matching edition and an existing target for every claim.

For hand-written notes use a tab-separated file. Substitute the exact base digest from
`public/edition/root.sha256` and an existing target.

```text
collection	urn:example:notes	1	urn:example:group	BASE_DIGEST	CC-BY-4.0	Reader behavior
one	semantics	interpretation	SPEC.md#top	urn:example:source	Compare the two reader roles.
```

Add a `collections` array to the trusted site catalog entry. Give each
item a relative `path` such as `notes` and the independently verified
`pin` of that directory. Choose Show independent annotations on a passage.
Any change to the base requires review and a new binding.

## Demonstrations

Run `node examples/format-spec/author.mjs BINARY` against the extracted
publisher. From the repository root run
`node examples/format-spec/atlas.mjs BINARY atlas` to build the 48
[programme assessments](../../docs/architecture/format-programme.md).
Serve that directory and open Atlas. These design assessments leave
implementation qualification open. The [interoperability study](study.md)
compares whole reads from two engines.

## Explore three editions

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
| `definition` | Map page key, pin path and canonical FormatSpec path |
| `mapping` | Map page key, pin path and canonical MappingSpec path |
| `walk` | Walkthrough page key, definition page key and sample path |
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
