<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Recover a CSV after a JSON exchange

This case exercises `csv-matrix-1` from [Profile N §N.1](../spec/fidelity/isotrip-fidelity-0.3.md).
The forward promise is an ordered matrix of strings. The return promise
is the complete original CSV, byte for byte.

## What reaches the receiver?

The [kit examples](../reference/isotrip-0.3/examples/) contain two rows.
Here the final column describes the bytes after the row.

| CSV syntax | Decoded cells | Ending |
| --- | --- | --- |
| `"0011",+01.2` | `["0011","+01.2"]` | CRLF |
| `7,"a,b"` | `["7","a,b"]` | LF |

The JSON primary is `[["0011","+01.2"],["7","a,b"]]`. It preserves the
leading zeros, plus sign and embedded comma. No numeric schema was
requested. The residual witness is

```json
["csv-shape-1",[["10","crlf"],["01","lf"]]]
```

A 1 quotes the corresponding cell. A 0 leaves it bare. Apply the flags
in row order, join with commas and append the recorded endings. The
receiver can perform this inverse before consulting the original for comparison.

## Ledger walkthrough

The [request](ledgers/csv.request.json) binds the residual kit control.
The [projection](ledgers/csv.projected.json) identifies three departures
from canonical spelling. The [realization](ledgers/csv.realized.json)
binds the report, matrix and exact formatted shape file. The compact
JSON above depicts the same value with different bytes.

| Feature | Contract | Projected after inspection | Realized in the kit |
| --- | --- | --- | --- |
| Ordered cell strings | Primary must carry all cells | Four strings can pass directly | All four match |
| CSV syntax, residual allowed | Witness can carry quote flags and endings | Two flag pairs and two endings suffice | Exact source recovered, no unrecovered losses |
| CSV syntax, intrinsic only | Canonical spelling must reproduce the input | Bare fields and mixed endings prevent recovery | Refused with `E_LOSS` for `csv-syntax`, no product |

An alternative valid CSV quoting every cell could yield the same matrix.
Equality of the cells cannot select the original spelling. Withhold or
substitute the witness and verification must fail. Editing the matrix also
breaks the original evidence pair. Recovery of an unedited pair establishes
no rule for putting an edit back into the CSV.

## Reproduce

From the repository root run the following on trusted inputs.

```sh
cd reference/isotrip-0.3
python3 -B exercise.py --native
```

Compare the residual and refusal request/report pairs in the examples
directory. From the repository root run
`python3 -B -m unittest discover -s conformance -p test_ledgers.py`.
The [ledger checks](../conformance/test_ledgers.py) reopen the files,
verify commitments, compare the matrix and rebuild the exact source.
Withhold the witness or change the last ending. Even a new matching
witness digest cannot make the changed spelling pass the return test.
