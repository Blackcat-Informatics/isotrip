<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-cli`

## Automatic

`isotrip convert` processes one file, builds its loss ledger and prints the
primary loss count and per-code totals to standard error. It stages files in
their destination directories and refuses existing output paths.

## Opt-in

Add a final `.json` or `.trig` path to save the ledger. A target such as
`csv.gz+sidecar` requests compressed CSV and a recovery archive if the
projection loses information.

## Maximum throughput

Specify the final encoding directly in the target to avoid writing an
intermediate file. Choose distinct output paths, including the appended `.itp`
name when a witness is produced.
The summary scans each step's realized entries once per declared loss code.
Include that work when measuring commands that produce many losses.

## Minimum memory

Omit the report path when counts suffice to avoid rendering and staging the
report file. Conversion reads up to 8 MiB plus a probe byte. Allow additional
space for the decoded unit, product and witness.

## Trade-offs

Temporary files require free space at each destination, which must be on a
filesystem with hard links. Publication uses individual file operations. A
late failure can leave earlier files in place, so inspect the destinations
before retrying.
