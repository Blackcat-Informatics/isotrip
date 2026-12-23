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
