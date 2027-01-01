<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Specification publications

A publication gives a specification reader the evidence for a claim and
directions to related claims. The unit of publication is an **edition**.
Its pin binds an absolute IRI, a positive decimal revision and the SHA-256
digest of its directory. A new revision preserves identifiers when they
still name the same subject. Quote both pin and identifier in a citation.

The reading contract has its own version, `isotrip-format-spec-1`.
The [structural definition](README.md) still determines which operations
a registry can compile. Include its exact declaration bytes and link them
as assets when publishing a format. Bind an applicable profile and mapping
through the [fidelity contract](../fidelity/isotrip-fidelity-0.3.md) to
make a translation claim. Publication by itself grants no operation,
translation route or authority to interpret a file.

## Directory and objects

Encode the directory and each page with the deterministic typed encoding
of `isotrip_format::canonical`. Each is a definite array of ten-element
arrays of UTF-8 text strings. Integers use canonical unsigned decimal
spelling, with no sign or leading zeros. Digests use 64 lowercase hexadecimal
characters. Byte ranges start at zero and exclude the end. A reference to
the source always means its original bytes, before text decoding.

| Record | Columns in order |
| --- | --- |
| First directory row | Edition IRI, version, title, summary, source revision, zero, edition revision, graph media type, license path, empty |
| Remaining directory rows | Page key, `page`, title, entry count, page digest, zero, encoded byte count, graph digest, collection, empty |
| Page row | ID, kind, label, body, source path, start, end, parent ID, collection, links |

Store the directory as `directory`, the canonical isotrip pin as `root.pin`
and its printable digest as `root.sha256`. Store each object under
`objects/<digest>`. The trusted host supplies the directory digest.
Reading it from an untrusted directory alongside the object provides no
authenticity. The host decides which editions to mount and which objects
to fetch. A locator in text never authorizes a network request.

A **page** groups related entries in reading order. A page key is unique,
nonempty and free of `#`. Split an ID at its first `#` to obtain the key
and local identifier. Later separators belong to the local identifier.
The `assets` page binds each original path to its digest and full extent.
A source-free entry uses an empty path and zero extent, except for an
asset whose extent describes its object. Retain the license, provenance
and attribution files with every offline copy.

A **link** consists of a relation, a tab and a target ID. Separate links
with a line feed. An empty column denotes no links. A relation prefixed
with `~` names the inverse direction. The parent column supplies the
forward containment relation. Preserve direction when presenting results.
The publisher resolves explicit edges and materializes inverses. An
unresolved relative link in source text leads to an `unresolved-link`
entry with the original passage and attempted destination. External links
stay in the source and confer no authority to load publication objects.
Hosts can offer destinations for copying and open web pages on explicit
activation.

## Graph and interpretation

Each page also has an RDF 1.2 dataset. The examples use N-Quads and the
default graph. Form a subject IRI from the edition IRI, `?revision=`,
the revision, `#` and lowercase hexadecimal UTF-8 bytes of the ID.
Use the namespace `https://isotrip.dev/specification/` for the literal
properties `id kind label text source start end parent authority links`
in column order and for the zero-based `ordinal`. The authority property
records the collection. Represent containment as `within` and other links
as IRI edges with the declared relation. Use
`https://blackcatinformatics.ca/gmeow/cites` for citations.
Read the literal terms of the frozen dataset in ordinal order to obtain
the portable page. Preserve shared identifiers across pages.

| Subject | Interpretation |
| --- | --- |
| Document, section, paragraph, table, row, grammar, diagram, term | A source anchor and containment preserve context. A table covers its rows. |
| Encoding, layout, registry, assignment, procedure, step, condition, applicability | An entry identifies the passage governing a particular decision. Its source supplies the full conditions. |
| Requirement, obligation, check, claim | A named rule retains its identifier. Preserve unnumbered text in place. A profile check is local to its profile. |
| Rationale, proposal, translated guide, concept | An explanation can cite a normative rule without inheriting its authority. |
| Example, field, fixture, case | Link example fields to exact byte ranges and governing rules. Overlapping fields are valid. A case links its description, input, expected values and any base or auxiliary material. |
| Observation, witness, author, editorial, discrepancy | Separate measured observations from expected values and witness declarations. An unresolved discrepancy or a missing run gives no positive result. |
| Edition, profile, comparison | Require the named peer digest. Compare requirement text only within a shared namespace. Classify identical, changed, added and removed text separately. Explicit similarity, difference and unknown correspondences across formats make no claim of equivalence. |

Document structure and lexical categories are navigation aids. Read the
whole passage and its parent for normative force. A change in requirement
text need not change behavior. A new identifier need not denote a new rule.
Profile comparisons juxtapose each side's declared checks without matching
by ordinal. Unmapped subjects have unknown correspondence.

## Publication checks

Reject duplicate identities, missing explicit endpoints, changed anchor
digests, extents outside a source, invalid line witnesses, missing peer
commitments and failed inventory or coverage claims. Do not expose a
partially written directory. Set byte budgets before loading a part and
validate the version, commitments and row shape before serving results.
An absent page, a missing entry, an exhausted budget, a cancelled operation
and an empty search are different outcomes.

See the [publisher example](../../examples/format-spec/README.md) and
[reader interfaces](../../blood/README.md) for the declaration operands
and host contracts.

## Optional indexes and annotations

Bind each supplement to one edition directory digest. Authenticate its
own directory independently. Keep edition bytes and authority unchanged.
Use the ten text fields and object digests above. Put the supplement
version in the first row's kind and the edition digest in its source.
In each remaining directory row store the page key, `page`, entry count,
graph digest or empty text, page digest, zero, byte count and three empty
fields. Check scope, digest and version before serving results.

For `isotrip-identifiers-1` take the suffix after the first number sign.
Sum its UTF-8 bytes modulo 256 and append the decimal result to `id-`.
This selects a partition. An identifier entry carries the local label,
the full target in its body and the original kind in its role. Keep all
matches and resolve the selected full identifier against the edition.

For `isotrip-claims-1` the first row carries the collection IRI, version,
author IRI, scope, edition digest, zero, positive revision, graph media
type, license and an empty field. The claims page stores identifier,
module, status, text, exact target, two zeros, an empty parent, evidence
IRI and an empty link field. Modules name the subject, for example
layout, semantics, loss, history or preservation. Status is one of
`normative`, `interpretation`, `suggestion`, `observation`, `hypothesis`,
`translation` and `dispute`. It expresses the contributor's position.
Even a normative assertion in a supplement cannot amend the edition.
Preserve competing records and show their attribution, scope, license
and digest. The graph uses Web Annotation targets and PROV attribution
and derivation. A translation targets the corresponding source passage.

## Review and search

For `isotrip-review-1`, put the prior edition digest in the header body
when comparing revisions. Use an empty body otherwise. A clean review
has only the header. The single optional page is `findings`. Each row
has ID `findings#STATE:LINE:ORDINAL`, rule code, level, explanation and
repair, source path, start and end byte offsets, empty parent, actor
and links. The level is `error`, `warning` or `note`. Lines start at one.
Zero denotes no line. Offsets are zero-based and exclude the end.
Use `passage` for the target and `related` for supporting passages.
An edition-wide finding has no target. State is `current` without a base.
Match prior findings by code, target and message, retaining multiplicity.
Use `new` and `persistent` for current findings and `resolved` for those
only in the base. Keep stale evidence active across unchanged revisions
until its observation changes or disappears. Resolve a resolved finding
against the base exclusively. In SARIF its artifact URI is
`urn:sha256:BASE#PATH` with the base edition digest and escaped source path.

For `isotrip-search-1`, use one page called `filters`. Store one row per
edition page with ID `filters#PAGE`, kind `trigrams`, page key as label
and a nonempty lowercase hexadecimal bit array as body. Use zero offsets
and empty remaining columns. For each identifier, label and body fold
ASCII capitals to lowercase. Interpret each consecutive triple of
UTF-8 bytes as three base-263 digits, most significant first. Reduce modulo the
number of bits and set the selected bit, least significant bit first.
Require every page exactly once. Skip a page only if a query triple is
absent. Verify candidates with the ordinary authenticated query. Shorter
queries visit every page.

## Generated reference pages

The publisher checks selected definition and mapping pins through the
operation registry. Use only source assets supplied by the project.
A mapping requires both declared endpoint pins. Preserve original
declarations and sample bytes. A placed-field example records the
admission result separately from its physical values. The relation
`bits-START-WIDTH` links each occurrence to its field declaration.
Count bits from the low bit of byte zero. The byte anchor covers every
touched byte. The `presence` edge identifies the controlling element.
An absent element has no decoded value even when its reserved storage
contains zeros. A successful physical read alone cannot establish that
the selected definition admits the example.

## Agent supplement

An `isotrip-agent-1` directory follows the supplement contract. Its header
body commits to the SHA-256 of `agent/manifest.json`. The manifest records
the edition digest, source revision, license path and a map of relative
text paths to digests. Its `overview.md` links to one page per edition
page. Use the lowercase SHA-256 of the UTF-8 page key as the filename stem
and the digest of the full entry ID as its fragment. Start text discovery
at `llms.txt`. A site with a review links its editorial findings in
`review.md`. With a base edition, `changes.md` lists added, changed and
removed passages under the two edition digests. Review state belongs to
the review pin. A report-only catalog carries the edition title and
`report_revision`. An absent revision is unknown.

The [publisher profile](../../crates/isotrip-format-spec/src/publisher.profile)
selects versioned column definitions for facts and offline records.
In a fact projection, copy named columns from the edition row, substitute
the typed value for `fact` and write the literal zero and empty columns.
Check the same projection against the edition before returning a fact.
Include its supplement header and pin with the answer.

Use the original page keys for projected facts. Store the target ID in
columns zero and four, the original kind, label and collection in their
usual columns, and one JSON value in the body. Set both offsets to zero
and leave the parent and links empty. The catalog supplies the independent
`agent` pin. A page with no facts has no descriptor in this supplement.
Preserve the original edition as the authority for wording and links.

- A definition or mapping carries the checked declaration, including
  exclusions, endpoints, field selection, inverse and loss policy.
  A field declaration pairs its schema field with its placement.
- A walkthrough example gives the definition key and admission code.
  Each element gives the bit offset, width, low-bit-first masks in
  byte order, kind, endianness, presence field ID, presence state,
  value and refusal flag. Read a value according to its kind. Integers
  use decimal strings to preserve precision. Apply the declared decimal
  exponent and unit to a scaled count. Byte strings use hexadecimal.
  Boolean text is `true` or `false`. Absence gives null.
- A scheduled case carries its input record with the expectation and
  expected fields. An authored observation carries its result label and
  detail. Neither establishes independent verification. A review with
  `stale-evidence` calls for a new observation.

## Offline inventory

The manifest of `isotrip-knowledge-1` records the edition count, the
ordered ten-column schema, an object inventory descriptor and a list of
record partition descriptors. Each descriptor binds a scope, record count
and file with path, byte size and SHA-256. Authenticate the manifest
separately. Verify every referenced file before activating the snapshot.

The files use UTF-8 JSON Lines with a final LF and no blank lines.

- `files.jsonl` contains objects with `path`, `bytes` and `sha256`. Resolve
  each logical path to the exact bytes in `objects/DIGEST`. Paths are
  relative to a fresh library root. The catalog lists only selected
  editions and authorized supplements. Part roots use the edition digest
  and part name. Original source paths remain in the asset inventory.
- Each `records-N.jsonl` contains arrays of ten text values in page order
  and then row order. Use the descriptor scope and ID together as identity.
  Interpret each row according to the scope's directory header. Preserve
  source extents, parents, directional links and competing claims. Decode
  a fact body once more as a JSON value. The original directories,
  canonical objects, graphs, declarations and license assets remain
  available by digest for independent reconstruction.

A replacement inventory is complete. Reuse verified content by digest,
replace changed paths and drop paths absent from the replacement. Treat
imports as immutable when sharing objects by hard link.

## Read-only tool design

The [tool schemas](agent-tools.schema.json) describe the proposed MCP
`tools/call` parameters and shared structured answer. The native command
and library implement the queries. No server is installed.

A future stdio adapter exposes six read-only tools. Bind the catalog,
trusted pin, allowed editions, authorized collection pins and limits at
startup. Accept no file paths, network locations, writes or live samples
in tool arguments. Restrict requests to the mounted set. Map `spec_list`,
`spec_search`, `spec_inspect`, `spec_compare` and `spec_evidence` to the
like-named queries. Route `spec_brief` by its task. Return the structured
answer as `structuredContent` with a text rendering of the same page.
Use a tool error for invalid requests, damaged objects and stale cursors.
Forward cancellation to the request token and discard cancelled replies.
Pass an opaque cursor only with the same inputs and mounted pins.
Expose read-only resources under `spec://PIN/overview` and
`spec://PIN/entry/ID` with a percent-encoded full identifier. Resolve
them through the mounted catalog and verified objects only.
