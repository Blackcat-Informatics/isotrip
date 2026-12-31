<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Publishing a profile

This area is for versioned profile instances. The [profile language](../spec/profiles/README.md)
defines what a declaration means. The [climate walkthrough](../examples/climate.md)
shows how to combine independently published pieces. Its
[offline catalog](climate/catalog.json) pairs each local file with a
language 1 pin. Verify the expected root independently before resolving
imports. The [rows](climate/rows.json) and [expected RDF](climate/expected.trig)
are synthetic examples under CC-BY-4.0.

## Run the compiler

Use [`isotrip-profile`](../crates/isotrip-profile/src/lib.rs) for the
logical contract of language 1. Run the climate and unrelated inventory
examples from the repository root with
`cargo test --locked --release -p isotrip-profile`.

1. Supply an independently selected `Pin`, an authorized `Store`, the
   permitted logical `Binding` directions and inclusive `Amounts` to
   `Profile::compile`. Pin any additional vocabulary interpretation.
   Inspect `closure()` for the dependency order and edges, `contributions()`
   for the assignments and their sources and `fields()` for effective bounds.
2. Call `open` with the exact source bytes, digest and codec before decoding.
   A trusted physical decoder checks its file preconditions and supplies
   the complete ordered table and decompressed byte count to `Input::project`.
   For logical JSON row evidence only, call `Input::project_json` instead.
   Set `require_support` to refuse any opposed or unresolved target.
3. Inspect `Projection` for row and field occurrences, subject-bound facts,
   assessments and the two named graphs. Pass the reopened dataset alone
   to `recover` on the authorized output profile. After physical writing,
   decode again and pass the actual output rows to `validate_output`.
   Require `view_equal` before committing. Check `same_authority` separately
   when the claim requires the original type identity.

The [resource counters](../crates/isotrip-profile/src/limits.rs) reset
per operation. Inspect `charges()` on the compiled profile and projection.
The caller's `Depth` ceiling bounds the JSON nesting of a declaration, and a
type expression nests at most 64 levels whatever that ceiling holds. Scratch covers admitted
parser and RDF buffers plus logical space for temporary indices, decoded
cells and evidence records. Caller-owned inputs, allocator overhead,
spare capacity and fixed stack state are separate. The physical adapter
must enforce its own byte, encoding, offset and allocation limits before
expansion or serialization. No physical preservation claim follows from
the logical comparison alone.

## Publication checklist

1. Choose a stable publisher-controlled identity and revision. Identify the
   physical format specification and the source vocabulary for each concept.
2. Describe the admitted structure, deterministic RDF projection, datatype
   authority and inverse conditions. Pin imported revisions, required
   contexts and expected commitments. Document what the publisher can
   redistribute.
3. State each direction separately. Supply preservation claims, loss
   conditions, refusal examples and a witness extraction rule where needed.
4. Distribute the definition, dependency manifest, human explanation and
   [cases](../vectors/README.md) so an independent reader can validate the
   selected claims offline.

Publication can happen in the publisher's own repository. A receiver
decides which dependencies and executable capabilities to admit. An
unknown required operation prevents that claim. An optional projection
may still be available when its own prerequisites are satisfied.

A useful acceptance exercise is to replace the storage binding while
retaining a domain profile. Compare the resulting interpretations,
report exclusions and show which claims still have evidence.
