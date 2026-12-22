<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Comparing physical strategies

Choose inputs and a named [comparison](../spec/fidelity/isotrip-fidelity-0.3.md)
before measuring. State the build, host, limits, cache state, trust boundary,
dependencies and verification work. Compare candidates that satisfy the
same request.

| Workload | Measure | Correctness check |
| --- | --- | --- |
| Ontology lookup | Bytes fetched, range count, peak memory and first verified answer | Compare numeric joins and quoted terms with ordinary RDF reads |
| Stream delivery | Time and work to the next commit, retained memory and cancellation cost | Truncated input cannot commit an incomplete unit |
| Native exchange | Primary, witness and dependency sizes, conversion and inverse time | Reopen the target and check the promised recovery |
| Field codec | Packet size, stack, code size and operation cost | Match known packets and reject invalid inputs |

Start with the frozen [ontology experiments](../reference/isotrip-0.3/ontology/README.md)
or [stream study](../reference/isotrip-0.3/stream-study/README.md).
Publish the input revision, trial set, measurements and exclusions. A
smaller partial read cannot demonstrate a faster full validation.
