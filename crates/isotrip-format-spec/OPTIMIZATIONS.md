<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Publishing a specification

## Automatic

Sources with identical bytes share an object. The publisher indexes the
source once and stores independent graph and reading views of each page.

## Opt-in

Supply comparison declarations only when both editions are available.
A consumer can retain the directory and fetch individual objects as needed.

## Maximum throughput

Keep the verified source export between builds. Reuse a reader instance
for a sequence of queries against the same directory.

## Minimum memory

Bound individual parts with the publication limit. The publisher retains the
edition index and reads one source at a time. Distribute large examples as
independent files. Lower the host cache limit to retain fewer objects.

## Trade-offs

The graph and reading views repeat text. A portable reader can open one
page without parsing a dataset or loading other pages. A full text search
visits every page in its selected collection.
