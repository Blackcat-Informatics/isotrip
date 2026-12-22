<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Reference materials

The [0.3 implementation and experiment kit](isotrip-0.3/README.md) is a
frozen input to comparisons. Its three draft copies identify the contracts
used by its fixtures. Read the [maintained drafts](../spec/README.md) for
current specification work.

Run from the repository root on a trusted checkout.

```sh
cd reference/isotrip-0.3
sha256sum --check --quiet SHA256SUMS
python3 -B exercise.py --native
```

The first command after changing directories checks the listed files
against this copy of the manifest. The second reproduces the native exchange
and checks the outputs. See [provenance](../PROVENANCE.md) for source trust.

Keep changes to generators, examples and measurements outside this snapshot.
Link a [new vector](../vectors/README.md) to the exact source case and record
the expected difference. Never update the frozen manifest to accept drift.
