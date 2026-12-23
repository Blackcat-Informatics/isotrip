<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-org`

## Automatic

`analyze` records nodes as spans. `Document::spelling` returns a slice of the
source and `Document::nodes` exposes the existing node array.

## Opt-in

Build a `Profile` with the ordered task words and explicit limits for source
bytes, node count and heading depth. Preserve the profile when applying edits.

## Maximum throughput

Submit compatible changes in one `Document::edit` call against the same base
identity. This shares the splice and verification reparse. Repeated `heading`
lookups each scan the nodes for matching IDs.

## Minimum memory

Read node spellings directly when inspecting a file. Allow for detail nodes as
well as physical lines when setting `Limits::nodes`. Project to RDF only when
the graph is required.

## Trade-offs

An edit holds the original text while producing and verifying replacement
text. The base identity prevents applying offsets from an earlier revision.
Resolve headings again after a change.
